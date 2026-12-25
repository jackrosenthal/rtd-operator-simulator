//! Renders landmarks from streets and tracks that pass them, without a window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{Horizon, RailGraph, RoadClass, RoadGraph, TERRAIN_CELLS, Tile};
use rtd_procgen::facades::Detail;
use rtd_procgen::kit::{self, Builder, Skin};
use rtd_procgen::landmarks::{self, Materials, Status};
use rtd_procgen::paint::GroundMaterials;
use rtd_procgen::palette::Palette;
use rtd_procgen::streets::Streets;
use rtd_procgen::{TileInput, ground};
use rtd_render::*;
use rtd_world::surface::SurfaceBuilder;

/// Midsummer, before any holiday lights.
const DAY: u32 = 172;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Hours after midnight, local time.
    #[arg(long, value_delimiter = ',', default_value = "10")]
    hours: Vec<f64>,
    /// Month and day.
    #[arg(long, default_value = "9-21")]
    date: String,
    /// Tiles of streets and ordinary buildings around the camera, in each
    /// direction, or -1 for the landmark by itself.
    #[arg(long, default_value_t = 2, allow_negative_numbers = true)]
    reach: i32,
    #[arg(long, default_value_t = 12)]
    frames: u32,
    #[arg(long, default_value_t = 960)]
    width: u32,
    /// Print triangle counts of every landmark instead of rendering.
    #[arg(long)]
    budget: bool,
    /// Views from the list in the source, landmark ids, or landmark ids with
    /// a camera, e.g., `capitol@270,120,3`: seen from bearing 270 degrees,
    /// 120 m away, and 3 m up.
    views: Vec<String>,
}

/// Name, latitude, longitude, compass heading, pitch, and vertical field of
/// view in degrees.
const VIEWS: &[(&str, f64, f64, f64, f64, f32)] = &[
    ("i25-58th", 39.80150, -104.98830, 187.0, 1.5, 26.0),
    ("speer-federal", 39.75990, -105.02445, 119.0, 3.0, 34.0),
    ("davidson-mesa", 39.95420, -105.17300, 285.0, 1.5, 34.0),
    ("colfax-west", 39.74030, -105.06500, 270.0, 2.0, 34.0),
    ("sixth-west", 39.72550, -105.06500, 272.0, 2.0, 34.0),
    ("colfax-east", 39.74010, -104.97000, 268.0, 4.0, 45.0),
    ("i25-broadway", 39.70910, -104.98762, 1.0, 2.0, 26.0),
    ("pena", 39.84100, -104.72500, 80.0, 1.5, 26.0),
    ("park-avenue", 39.76060, -104.98550, 215.0, 6.0, 50.0),
    ("speer-stout", 39.74180, -104.99800, 330.0, 8.0, 60.0),
    ("table-mesa", 39.98600, -105.23600, 262.0, 6.0, 40.0),
    ("golden-us6", 39.74000, -105.21000, 330.0, 3.0, 50.0),
];

struct View {
    name: String,
    camera: Camera,
    /// Least height over distance of the landmarks to draw.
    least: f64,
}

struct World {
    data: PathBuf,
    surfaces: SurfaceBuilder,
    tiles: HashMap<TileId, Option<Tile>>,
}

impl World {
    fn tile(&mut self, id: TileId) -> Option<&Tile> {
        self.tiles
            .entry(id)
            .or_insert_with(|| pack::load(&pack::tile_path(&self.data, id)).ok())
            .as_ref()
    }

    fn height(&mut self, p: DVec2) -> Option<f32> {
        let tile = self.tile(TileId::containing(p))?;
        let q = (p - tile.id.origin()) / (TILE_SIZE / TERRAIN_CELLS as f64);
        let (i, j) = (q.x as usize, q.y as usize);
        let z = |i: usize, j: usize| {
            tile.terrain[j.min(TERRAIN_CELLS) * (TERRAIN_CELLS + 1) + i.min(TERRAIN_CELLS)]
        };
        let t = q.fract().as_vec2();
        let low = z(i, j) + (z(i + 1, j) - z(i, j)) * t.x;
        let high = z(i, j + 1) + (z(i + 1, j + 1) - z(i, j + 1)) * t.x;
        Some(low + (high - low) * t.y)
    }

    /// Points on streets and tracks in the tiles around a place.
    fn ways(&mut self, at: DVec2, reach: i32) -> Vec<DVec3> {
        let mid = TileId::containing(at);
        let mut out = Vec::new();
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                let id = TileId {
                    x: mid.x + dx,
                    y: mid.y + dy,
                };
                let Some(tile) = self.tile(id) else { continue };
                let (roads, rails) = (tile.roads.clone(), tile.rails.clone());
                let road = roads.iter().map(|e| &self.surfaces.roads.edges[e.ix()]);
                let road = road.filter(|e| {
                    !e.tunnel && (e.class <= RoadClass::Tertiary || e.class == RoadClass::Busway)
                });
                let rail = rails.iter().map(|e| &self.surfaces.rails.edges[e.ix()]);
                let rail = rail.filter(|e| !e.tunnel && !e.yard);
                let lines = road.map(|e| &e.points).chain(rail.map(|e| &e.points));
                for line in lines {
                    for w in line.windows(2) {
                        let [a, z] = [w[0], w[1]].map(|p| Vec3::from(p).as_dvec3());
                        let n = (a.distance(z) / 12.0).ceil().max(1.0) as u32;
                        out.extend((0..n).map(|i| a.lerp(z, i as f64 / n as f64)));
                    }
                }
            }
        }
        out
    }

    /// Share of the sight line to `target` that buildings hide.
    fn hidden(&mut self, eye: DVec3, target: DVec3, near: f64) -> f64 {
        let l = eye.distance(target);
        let n = ((l - near) / 6.0).max(1.0) as u32;
        let mut hits = 0;
        for i in 0..n {
            let p = eye.lerp(target, i as f64 * 6.0 / l);
            let q = p.truncate();
            if landmarks::replaces(q) {
                hits += 1;
                continue;
            }
            let Some(tile) = self.tile(TileId::containing(q)) else {
                continue;
            };
            hits += tile.buildings.iter().any(|b| {
                (b.base + b.height) as f64 > p.z
                    && kit::contains(&kit::ring(&b.footprint.outer), q.as_vec2())
            }) as u32;
        }
        hits as f64 / n as f64
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let gpu = Gpu::headless(&args.gpu)?;
    let mut renderer = Renderer::new(gpu, Settings::new(Quality::Medium), &args.data.dir);
    let palette = Palette::new(renderer.uploader());
    let materials = Materials::new(renderer.uploader(), &palette);
    let load = |name: &str| args.data.dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&load("rails.bin"))?);
    let streets = Streets::new(&roads, &rails);
    if args.budget {
        return budget(&args, &palette, &materials, &streets);
    }
    let horizon: Arc<Horizon> = Arc::new(pack::load(&load("horizon.bin"))?);
    let paint = GroundMaterials::new(renderer.uploader());
    let mut world = World {
        surfaces: SurfaceBuilder::new(roads, rails)
            .with_horizon(horizon.clone())
            .with_stored(&args.data.dir),
        tiles: HashMap::new(),
        data: args.data.dir.clone(),
    };
    let views: Vec<View> = args
        .views
        .iter()
        .map(|v| view(&mut world, v))
        .collect::<Result<_>>()?;
    let up = renderer.uploader().clone();
    let mut scenes = Vec::new();
    let mut built = HashMap::new();
    for v in &views {
        let mut scene = Scene::new();
        populate(
            &mut world,
            &mut scene,
            &up,
            &paint,
            v.camera.position,
            args.reach,
        );
        let hole = (args.reach as f64 + 0.5) * TILE_SIZE;
        let hills = range(&horizon, v.camera.position.truncate(), hole);
        let mesh = up.upload_mesh(&hills);
        scene.add(Instance {
            cast_shadows: false,
            ..Instance::new(mesh, Transform::at(v.camera.position.with_z(0.0)))
        });
        let (mut lights, mut clocks) = (Vec::new(), Vec::new());
        for e in landmarks::entries() {
            let d = e.plan().distance(v.camera.position.truncate());
            if e.status != Status::Modeled || d > 60_000.0 || (e.height as f64) < d * v.least {
                continue;
            }
            let (meshes, origin, lamps, faces) = built.entry(e.id.clone()).or_insert_with(|| {
                let ground = std::cell::RefCell::new(&mut world);
                let height = |p| ground.borrow_mut().height(p).or_else(|| far(&horizon, p));
                let b = landmarks::build(e, &palette, &materials, DAY, &streets, height);
                let meshes: Vec<_> = b.pieces.iter().map(|p| up.upload_lods(p)).collect();
                (meshes, b.origin, b.lights, b.clocks)
            });
            for mesh in meshes.iter() {
                scene.add(Instance::new(*mesh, Transform::at(*origin)));
            }
            clocks.extend(faces.iter().cloned());
            if d < 1500.0 {
                lights.extend(lamps.iter().cloned());
            }
        }
        scenes.push((scene, lights, clocks));
    }
    renderer.flush_uploads();
    let capture = Capture::new(renderer.gpu(), args.width, args.width * 9 / 16);
    let (month, day) = args.date.split_once('-').context("date is month-day")?;
    let (month, day): (u32, u32) = (month.parse()?, day.parse()?);
    for hour in &args.hours {
        let night = !(7.0..18.5).contains(hour);
        for (v, (scene, lights, clocks)) in views.iter().zip(&mut scenes) {
            let offset = if (3..11).contains(&month) { 6.0 } else { 7.0 };
            scene.environment.unix_time = utc(2026, month, day, hour + offset);
            let ids: Vec<_> = lights
                .iter()
                .filter(|_| night)
                .map(|l| scene.add_light(*l))
                .collect();
            let hands: Vec<_> = clocks
                .iter()
                .map(|c| {
                    let mesh = up.upload_lods(&[c.lod((hour * 60.0) as u32)]);
                    scene.add(Instance::new(mesh, Transform::at(c.origin)))
                })
                .collect();
            scene.cut();
            // Long steps let the exposure settle.
            for i in 0..args.frames {
                let dt = if i < args.frames / 2 { 1.0 } else { 1.0 / 60.0 };
                renderer.render(scene, &v.camera, dt, capture.target(), |_| {});
            }
            for id in ids {
                scene.remove_light(id);
            }
            for id in hands {
                scene.remove(id);
            }
            let file = args.out.join(format!("{}-{hour:02.0}.png", v.name));
            capture.save_png(renderer.gpu(), &file)?;
            let s = renderer.stats();
            println!("{}: {} draws, {} triangles", v.name, s.draws, s.triangles);
        }
    }
    Ok(())
}

fn budget(args: &Args, palette: &Palette, materials: &Materials, streets: &Streets) -> Result<()> {
    for e in landmarks::entries() {
        let skip = !args.views.is_empty() && !args.views.contains(&e.id);
        if e.status != Status::Modeled || skip {
            continue;
        }
        let b = landmarks::build(e, palette, materials, DAY, streets, |_| None);
        for piece in &b.pieces {
            let n: Vec<_> = piece.iter().map(|l| l.mesh.indices.len() / 3).collect();
            println!("{} {n:?} {}", e.id, b.lights.len());
        }
        for show in &b.shows {
            let n: Vec<_> = show.lods.iter().map(|l| l.mesh.indices.len() / 3).collect();
            println!("{} {n:?} x{}", e.id, show.phases.len());
        }
    }
    Ok(())
}

fn view(world: &mut World, name: &str) -> Result<View> {
    if let Some(&(_, lat, lon, heading, pitch, fov)) = VIEWS.iter().find(|v| v.0 == name) {
        let p = geo::project(lat, lon);
        // Stand on the nearest major road.
        let ways = world.ways(p, 1);
        let near = ways.iter().min_by(|a, b| {
            let d = |q: &DVec3| q.truncate().distance(p);
            d(a).total_cmp(&d(b))
        });
        let eye = *near.context("no road nearby")? + DVec3::Z * 2.4;
        let (h, t) = (heading.to_radians(), pitch.to_radians().tan());
        let mut camera = Camera::look_at(eye, eye + DVec3::new(h.sin(), h.cos(), t));
        camera.fov_y = fov.to_radians();
        return Ok(View {
            name: name.into(),
            camera,
            least: 0.0025,
        });
    }
    let (id, spot) = match name.split_once('@') {
        Some((id, s)) => (id, Some(s)),
        None => (name, None),
    };
    let Some(e) = landmarks::entries().iter().find(|e| e.id == id) else {
        bail!("unknown view {name}");
    };
    let at = e.plan();
    let z = world.height(at).unwrap_or(e.ground) as f64;
    let (h, w) = (e.height as f64, e.size[0].max(e.size[1]) as f64);
    let aim = at.extend(z + h * 0.45);
    let eye = if let Some(s) = spot {
        let v: Vec<f64> = s.split(',').filter_map(|v| v.parse().ok()).collect();
        let [bearing, dist, up] = v[..] else {
            bail!("a camera is bearing,distance,height");
        };
        let b = bearing.to_radians();
        let p = at + DVec2::new(b.sin(), b.cos()) * dist;
        p.extend(world.height(p).unwrap_or(z as f32) as f64 + up)
    } else {
        let fit = (h * 1.4).max(w * 0.6).max(16.0) + w * 0.5;
        let ways = world.ways(at, if fit > 400.0 { 3 } else { 1 });
        let mut near: Vec<(f64, DVec3)> = ways
            .into_iter()
            .map(|p| ((p.truncate().distance(at) / fit).ln().abs(), p))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(400);
        let step = (near.len() / 60).max(1);
        let scored = near.iter().step_by(step).map(|(s, p)| {
            let eye = *p + DVec3::Z * 2.4;
            (s + 9.0 * world.hidden(eye, aim, w * 0.55), eye)
        });
        let best = scored.min_by(|a, b| a.0.total_cmp(&b.0));
        best.map_or(at.extend(z + 2.4) - DVec3::Y * fit, |b| b.1)
    };
    let mut camera = Camera::look_at(eye, aim);
    let d = eye.distance(aim);
    let need = (h * 0.62).max(w * 0.33).atan2(d - w * 0.3) * 2.0;
    camera.fov_y = need.clamp(0.12, 1.25) as f32;
    let (lat, lon) = geo::unproject(eye.truncate());
    println!("{name}: from {lat:.5}, {lon:.5}, {d:.0} m away");
    Ok(View {
        name: id.into(),
        camera,
        least: 0.015,
    })
}

/// Built streets close to the eye, and plain ones farther out.
fn populate(
    world: &mut World,
    scene: &mut Scene,
    up: &Uploader,
    paint: &GroundMaterials,
    eye: DVec3,
    reach: i32,
) {
    let mid = TileId::containing(eye.truncate());
    for dx in -reach..=reach {
        for dy in -reach..=reach {
            let id = TileId {
                x: mid.x + dx,
                y: mid.y + dy,
            };
            if world.tile(id).is_none() {
                continue;
            }
            let tile = world.tiles[&id].as_ref().unwrap();
            let SurfaceBuilder { roads, rails, .. } = &world.surfaces;
            let o = id.origin();
            let near = eye.truncate().clamp(o, o + TILE_SIZE);
            let built = near.distance(eye.truncate()) < 300.0;
            if built {
                let surface = world.surfaces.build(tile);
                let input = TileInput {
                    tile,
                    roads,
                    rails,
                    surface: &surface,
                };
                for p in ground::build(&input, &world.surfaces, paint, Detail::Near) {
                    let mesh = up.upload_lods(&p.lods);
                    scene.add(Instance {
                        cast_shadows: p.cast_shadows,
                        ..Instance::new(mesh, Transform::at(p.origin))
                    });
                }
            }
            let mesh = up.upload_mesh(&stand_in(roads, rails, tile, !built));
            scene.add(Instance::new(mesh, Transform::at(o.extend(0.0))));
        }
    }
}

/// Plain streets and buildings for context.
fn stand_in(roads: &RoadGraph, rails: &RailGraph, tile: &Tile, streets: bool) -> MeshData {
    let mut b = Builder::new();
    let o = tile.id.origin();
    let cell = TILE_SIZE as f32 / TERRAIN_CELLS as f32;
    let grass = Skin::from(Surface::Grass);
    let rows = if streets { TERRAIN_CELLS } else { 0 };
    for j in 0..rows {
        for i in 0..TERRAIN_CELLS {
            let p = |a: usize, c: usize| {
                let z = tile.terrain[(j + c) * (TERRAIN_CELLS + 1) + i + a];
                Vec3::new((i + a) as f32 * cell, (j + c) as f32 * cell, z - 0.05)
            };
            b.tri(grass, [p(0, 0), p(1, 0), p(1, 1)]);
            b.tri(grass, [p(0, 0), p(1, 1), p(0, 1)]);
        }
    }
    let road = tile.roads.iter().map(|e| &roads.edges[e.ix()]);
    let road = road
        .filter(|e| !e.tunnel && e.class <= RoadClass::Busway)
        .map(|e| {
            (
                &e.points,
                e.lanes.iter().map(|l| l.width).sum::<f32>(),
                Surface::Asphalt,
            )
        });
    let rail = tile.rails.iter().map(|e| &rails.edges[e.ix()]);
    let rail = rail
        .filter(|e| !e.tunnel)
        .map(|e| (&e.points, 2.8, Surface::Ballast));
    for (points, width, surface) in road.chain(rail).filter(|_| streets) {
        for w in points.windows(2) {
            let l = |p: [f32; 3]| {
                let q = DVec2::new(p[0] as f64, p[1] as f64) - o;
                q.as_vec2().extend(p[2])
            };
            let (a, z) = (l(w[0]), l(w[1]));
            let n = (z - a).cross(Vec3::Z).normalize_or_zero() * width / 2.0;
            b.quad(surface, [a + n, z + n, z - n, a - n]);
        }
    }
    for h in &tile.buildings {
        let ring = kit::ring(&h.footprint.outer);
        if landmarks::replaces(kit::centroid(&ring).as_dvec2()) {
            continue;
        }
        let ring: Vec<Vec2> = ring.iter().map(|p| (p.as_dvec2() - o).as_vec2()).collect();
        let k = kit::Rng::at(ring[0].x, ring[0].y).range(0.75, 1.0);
        let skin = Skin::from(Surface::Stucco).shaded(k);
        let z = h.base + h.min_height;
        b.slab(skin, &kit::polygon(&ring), z, h.base + h.height);
    }
    b.finish()
}

fn far(h: &Horizon, p: DVec2) -> Option<f32> {
    let q = (p - DVec2::from(h.origin)) / h.cell as f64;
    let (i, j) = (q.x as usize, q.y as usize);
    (q.min_element() >= 0.0 && i < h.width as usize)
        .then(|| h.elevation.get(j * h.width as usize + i).copied())
        .flatten()
}

/// Mountains and plains beyond the tiles, relative to `eye` in plan.
fn range(h: &Horizon, eye: DVec2, hole: f64) -> MeshData {
    let mut b = Builder::new();
    let (w, n) = (h.width as usize, h.height as usize);
    let at = |i: usize, j: usize| {
        let p = DVec2::from(h.origin) + DVec2::new(i as f64, j as f64) * h.cell as f64;
        (p - eye).as_vec2().extend(h.elevation[j * w + i])
    };
    let land = kit::rgb(0x7d7a5c);
    let forest = kit::rgb(0x46523f);
    let rock = kit::rgb(0x7c776f);
    let snow = kit::rgb(0xe8ebee);
    let dirt = Skin::from(Surface::Grass);
    // Every sample nearby, and a coarse grid beyond.
    const NEAR: f32 = 9000.0;
    for step in [1, 4] {
        for j in (0..n - step).step_by(step) {
            for i in (0..w - step).step_by(step) {
                let mut p = [
                    at(i, j),
                    at(i + step, j),
                    at(i + step, j + step),
                    at(i, j + step),
                ];
                let far = at(i / 4 * 4, j / 4 * 4).truncate().abs().max_element() > NEAR;
                if far != (step == 4) {
                    continue;
                }
                for q in &mut p {
                    // Tuck the coarse land under the tiles.
                    if (q.truncate().abs().max_element() as f64) < hole {
                        q.z -= 25.0;
                    }
                    let r = q.truncate().length();
                    q.z -= r * r * 0.87 / 12_742_000.0;
                }
                let z = h.elevation[j * w + i];
                let color = match z {
                    z if z < 1850.0 => land,
                    z if z < 3450.0 => forest,
                    z if z < 3750.0 => rock,
                    _ => snow,
                };
                b.quad(Skin::new(dirt.mat, color), p);
            }
        }
    }
    b.finish()
}
