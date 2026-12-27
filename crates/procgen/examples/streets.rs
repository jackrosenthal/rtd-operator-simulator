//! Renders streets of real places to PNG files, without a window.
//!
//! `streets --place colfax-broadway --view driver --view above --out <dir>`

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{TILE_SIZE, TileId, project};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{EdgeIx, Horizon, LaneKind, RoadGraph, Tile};
use rtd_procgen::facades::Detail;
use rtd_procgen::horizon::{Backdrop, Budget, SnowLine};
use rtd_procgen::landmarks::{self, Status};
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Furniture, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, ground, paint::GroundMaterials, snow};
use rtd_render::*;
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::cover::Conditions;
use rtd_world::surface::ribbon::{street, xy};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
    /// Names from `PLACES`, or `lat,lon,heading`.  Headings are degrees
    /// clockwise from north, and the camera moves to the closest lane.
    #[arg(long, required = true, allow_hyphen_values = true)]
    place: Vec<String>,
    /// `driver`, `above`, `plan`, `low`, or `west`.
    #[arg(long, default_value = "driver")]
    view: Vec<String>,
    /// Meters to load around the camera.
    #[arg(long, default_value_t = 700.0)]
    radius: f64,
    /// Meters to move forward and to the right.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    forward: f64,
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    right: f64,
    /// Meters covered by the `plan` view.
    #[arg(long, default_value_t = 80.0)]
    span: f64,
    /// Move to a lane in a tunnel.
    #[arg(long)]
    tunnel: bool,
    /// Move to a track.
    #[arg(long)]
    rail: bool,
    /// Meters to lift the camera.
    #[arg(long, default_value_t = 0.0)]
    raise: f64,
    #[arg(long)]
    night: bool,
    #[arg(long)]
    wet: bool,
    /// `storm` for falling snow, `plowed` for the cold morning after, or `melt`.
    #[arg(long)]
    snow: Option<String>,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
}

/// Name, the streets that meet, and the heading.
const PLACES: &[(&str, &str, &str, f64)] = &[
    ("colfax-broadway", "Colfax Avenue", "Broadway", 270.0),
    ("16th-lawrence", "16th Street", "Lawrence Street", 315.0),
    ("civic-center", "Broadway", "16th Avenue", 0.0),
    ("union-station", "17th Street", "Wynkoop Street", 315.0),
    ("i25-us36", "I 25", "US 36", 340.0),
    (
        "colfax-colorado",
        "East Colfax Avenue",
        "Colorado Boulevard",
        90.0,
    ),
    ("broadway-27th-way", "Broadway", "27th Way", 330.0),
    ("stout-18th", "Stout Street", "18th Street", 45.0),
];

/// Name, latitude, longitude, and heading.
const SPOTS: &[(&str, f64, f64, f64)] = &[
    ("hampden-parker", 39.65250, -104.83190, 90.0),
    ("lynx-madison", 39.74009, -104.94620, 270.0),
    ("lynx-downing", 39.74000, -104.97340, 90.0),
    ("canyon-tunnel", 40.0071, -105.3331, 215.0),
    ("canyon-wall", 40.0053, -105.3372, 297.0),
    ("canyon-elephant", 40.0057, -105.3507, 267.0),
    ("canyon-narrows", 40.0054, -105.3448, 300.0),
    ("canyon-falls", 40.0040, -105.4080, 230.0),
    ("canyon-dam", 39.9723, -105.4770, 250.0),
];

fn main() -> Result<()> {
    let args = Args::parse();
    let dir = args.data.dir.clone();
    let roads = Arc::new(pack::load(&dir.join("pack/roads.bin"))?);
    let rails = Arc::new(pack::load(&dir.join("pack/rails.bin"))?);
    let horizon: Arc<Horizon> = Arc::new(pack::load(&dir.join("pack/horizon.bin"))?);
    let builder = SurfaceBuilder::new(roads, rails)
        .with_horizon(horizon.clone())
        .with_stored(&dir);
    let mut renderer = Renderer::new(
        Gpu::headless(&args.gpu)?,
        Settings::new(Quality::High),
        &dir,
    );
    let up = renderer.uploader().clone();
    let materials = GroundMaterials::new(&up);
    let backdrop = Arc::new(Backdrop::new(
        horizon.clone(),
        &builder,
        Budget::new(1.0),
        &up,
    ));
    let palette = Palette::new(&up);
    let monuments = landmarks::Materials::new(&up, &palette);
    let library = Library::new(palette, if args.snow.is_some() { 363 } else { 264 });
    let streets = Streets::new(&builder.roads, &builder.rails);
    let service = Service::new(&pack::load(&dir.join("pack/network.bin"))?);

    let winter: Option<Conditions> = args.snow.as_deref().map(|kind| match kind {
        "storm" => Conditions {
            snow: 0.07,
            plowed: 0.15,
            sanded: 0.1,
            temperature: -5.0,
            wet: 0.0,
        },
        "melt" => Conditions {
            snow: 0.06,
            plowed: 0.95,
            sanded: 0.5,
            temperature: 3.0,
            wet: 0.35,
        },
        _ => Conditions {
            snow: 0.12,
            plowed: 0.85,
            sanded: 0.6,
            temperature: -4.0,
            wet: 0.05,
        },
    });
    for place in &args.place {
        let (name, near, heading) = find(place, &builder.roads)?;
        let turn = (90.0 - heading).to_radians();
        let ahead = DVec2::from_angle(turn);
        // Stand back from the junction, in the lane.
        let start = near - ahead * 32.0 + ahead * args.forward;
        let found = if args.rail {
            track(&builder, start, ahead, args.tunnel)
        } else {
            lane(&builder, start, ahead, args.tunnel)
        };
        let (at, ahead, z) = found.unwrap_or((start, ahead, 1600.0));
        let at = at - ahead.perp() * args.right;
        let r = (args.radius / TILE_SIZE).ceil() as i32;
        let c = TileId::containing(at);
        let ids: Vec<TileId> = (-r..=r)
            .flat_map(|y| (-r..=r).map(move |x| (x, y)))
            .map(|(x, y)| TileId {
                x: c.x + x,
                y: c.y + y,
            })
            .filter(|t| {
                let o = t.origin();
                at.clamp(o, o + TILE_SIZE).distance(at) < args.radius && !backdrop.claims(*t)
            })
            .collect();
        let t = Instant::now();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
        let built: Vec<(Tile, _, Vec<Placed>, Furniture)> = pool.install(|| {
            ids.par_iter()
                .filter_map(|&id| {
                    let tile: Tile = pack::load(&pack::tile_path(&dir, id)).ok()?;
                    let surface = builder.build(&tile);
                    let input = TileInput {
                        tile: &tile,
                        roads: &builder.roads,
                        rails: &builder.rails,
                        surface: &surface,
                    };
                    let mut placed = ground::build(&input, &builder, &materials, Detail::Near);
                    if let Some(c) = &winter {
                        placed.extend(snow::build(&input, &builder, c, &materials, Detail::Near));
                    }
                    let mut furniture =
                        props::build(&library, &streets, &service, &input, Detail::Near);
                    placed.append(&mut furniture.meshes);
                    Some((tile, surface, placed, furniture))
                })
                .collect()
        });
        println!("{name}: {} tiles in {:.1?}", built.len(), t.elapsed());
        for (i, b) in built.iter().enumerate().take(3) {
            let lods: Vec<Vec<usize>> =
                b.2.iter()
                    .map(|p| p.lods.iter().map(|l| l.mesh.indices.len() / 3).collect())
                    .collect();
            println!("  tile {i}: {lods:?}");
        }
        let surface = |p: DVec2, near: f64| {
            let id = TileId::containing(p);
            let s = built.iter().find(|b| b.0.id == id)?;
            s.1.at(p, near, 1e4)
        };
        let ground = surface(at, z)
            .with_context(|| format!("{name} has no ground; is the tile in the pack?"))?;

        if let Some(c) = &winter {
            for k in 0..6 {
                let p = at + ahead * (k as f64 * 25.0) - ahead.perp() * 0.9;
                let Some(hit) = surface(p, ground.z) else {
                    continue;
                };
                let cover = builder.cover(p, &hit, c);
                let shade = builder.shade(p, hit.z);
                println!(
                    "  +{} m: shade {shade:.2} friction {:.2} {cover:.2?}",
                    k * 25,
                    cover.friction(0.75)
                );
            }
        }

        let mut scene = Scene::new();
        scene.environment.unix_time = utc(2026, 9, 21, if args.night { 28.0 } else { 16.5 });
        if args.wet {
            scene.environment.weather = Weather::raining(0.5);
        }
        if let Some(c) = &winter {
            scene.environment.unix_time = utc(2026, 12, 29, if args.night { 25.5 } else { 17.5 });
            scene.environment.weather = match args.snow.as_deref() {
                Some("storm") => Weather::snowing(0.35),
                _ => Weather {
                    snow_cover: (c.snow * 8.0).min(1.0),
                    wetness: c.wet,
                    ..Weather::clear()
                },
            };
        }
        let mut meshes = Vec::new();
        for p in built.iter().flat_map(|b| &b.2) {
            let mesh = up.upload_lods(&p.lods);
            meshes.push(mesh);
            scene.add(Instance {
                cast_shadows: p.cast_shadows,
                ..Instance::new(mesh, Transform::at(p.origin))
            });
        }
        for f in built.iter().map(|b| &b.3) {
            let ids = f.populate(&mut scene);
            for &l in &f.lamps {
                scene.instance_mut(ids[l]).emissive = f32::from(args.night);
            }
            let lit = f.lights.iter().filter(|_| args.night);
            for l in f.always.iter().chain(lit) {
                scene.add_light(*l);
            }
        }
        for e in landmarks::entries() {
            if e.status != Status::Modeled || e.plan().distance(at) > e.height as f64 * 200.0 {
                continue;
            }
            let b = landmarks::build(
                e,
                &library.palette,
                &monuments,
                library.day,
                &streets,
                |p| Some(surface(p, e.ground as f64)?.z as f32),
            );
            for piece in &b.pieces {
                let mesh = up.upload_lods(piece);
                meshes.push(mesh);
                scene.add(Instance::new(mesh, Transform::at(b.origin)));
            }
        }
        let line = SnowLine {
            fresh: winter.map_or(0.0, |c| (c.snow * 9.0).min(0.9)),
            ..SnowLine::typical(if winter.is_some() { 363 } else { 264 })
        };
        let r = (args.radius * 0.7 / TILE_SIZE) as i32;
        let hole = (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y)));
        let hole = hole.map(|(x, y)| TileId {
            x: c.x + x,
            y: c.y + y,
        });
        let hole = hole.collect();
        let dress = Arc::new(backdrop.dress(&line, false));
        let far = backdrop.build(c, &hole, None, &dress, Budget::new(1.0), &materials);
        let mesh = up.upload_lods(&far.lods);
        meshes.push(mesh);
        scene.add(Instance {
            cast_shadows: false,
            ..Instance::new(mesh, Transform::at(far.origin))
        });
        renderer.flush_uploads();
        let eye = at.extend(ground.z + args.raise);
        let dir3 = ahead.extend(0.0);
        for view in &args.view {
            let camera = match view.as_str() {
                "driver" => {
                    let e = eye + DVec3::Z * 2.4;
                    Camera::look_at(e, e + dir3 * 30.0 - DVec3::Z * 2.2)
                }
                "low" => {
                    let e = eye + DVec3::Z * 1.5;
                    Camera::look_at(e, e + dir3 * 7.0 - DVec3::Z * 1.6)
                }
                "above" => Camera::look_at(eye - dir3 * 35.0 + DVec3::Z * 38.0, eye + dir3 * 22.0),
                "west" => {
                    let e = eye + DVec3::Z * 60.0;
                    Camera::look_at(e, e - DVec3::X * 100.0 + DVec3::Z * 1.0)
                }
                "plan" => {
                    let h = args.span / 2.0 / 27.5f64.to_radians().tan();
                    Camera::look_at(eye + DVec3::Z * h - dir3 * 0.05, eye)
                }
                v => anyhow::bail!("unknown view {v}"),
            };
            let capture = Capture::new(renderer.gpu(), args.width, args.height);
            // A few frames let temporal filters settle.
            for _ in 0..4 {
                renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_| {});
            }
            let path = args.out.join(format!("{name}-{view}.png"));
            capture.save_png(renderer.gpu(), &path)?;
            let s = renderer.stats();
            println!(
                "{}: {} instances, {} draws, {} triangles",
                path.display(),
                s.instances,
                s.draws,
                s.triangles
            );
        }
        for m in meshes {
            up.free_mesh(m);
        }
    }
    Ok(())
}

fn find(place: &str, g: &RoadGraph) -> Result<(String, DVec2, f64)> {
    if let Some(p) = PLACES.iter().find(|p| p.0 == place) {
        let on = |e: EdgeIx, name: &str| {
            let e = &g.edges[e.ix()];
            [e.name, e.ref_]
                .into_iter()
                .flatten()
                .any(|n| g.names[n as usize].contains(name))
        };
        let node = g
            .nodes
            .iter()
            .find(|n| [p.1, p.2].iter().all(|s| n.edges.iter().any(|e| on(*e, s))))
            .with_context(|| format!("{} and {} do not meet", p.1, p.2))?;
        let at = node
            .junction
            .map_or(node.pos, |j| g.junctions[j.ix()].center);
        return Ok((p.0.to_owned(), xy(at), p.3));
    }
    if let Some(p) = SPOTS.iter().find(|p| p.0 == place) {
        return Ok((p.0.to_owned(), project(p.1, p.2), p.3));
    }
    let v: Vec<f64> = place
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .with_context(|| format!("no place called {place}"))?;
    anyhow::ensure!(v.len() == 3, "expected lat,lon,heading");
    Ok((place.replace(',', "_"), project(v[0], v[1]), v[2]))
}

/// Middle of the closest lane that runs roughly along `ahead`, and the lane's
/// direction there.
fn track(b: &SurfaceBuilder, p: DVec2, ahead: DVec2, tunnel: bool) -> Option<(DVec2, DVec2, f64)> {
    let near = b.rails_within(p - 50.0, p + 50.0).into_iter();
    let edges = near
        .map(|ix| &b.rails.edges[ix.ix()])
        .filter(|e| e.tunnel == tunnel);
    let spots = edges.flat_map(|e| e.points.windows(2)).map(|w| {
        let (a, c) = (xy(w[0]), xy(w[1]));
        let d = (c - a).normalize_or_zero();
        let on = a + d * (p - a).dot(d).clamp(0.0, a.distance(c));
        (on, d * d.dot(ahead).signum(), w[0][2] as f64)
    });
    spots.min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
}

fn lane(b: &SurfaceBuilder, p: DVec2, ahead: DVec2, tunnel: bool) -> Option<(DVec2, DVec2, f64)> {
    let mut best: Option<(f64, DVec2, DVec2, f64)> = None;
    for ix in b.edges_within(p - 50.0, p + 50.0) {
        let e = &b.roads.edges[ix.ix()];
        if !street(e.class) || e.tunnel != tunnel {
            continue;
        }
        for w in e.points.windows(2) {
            let (a, c) = (xy(w[0]), xy(w[1]));
            let d = (c - a).normalize_or_zero();
            let on = a + d * (p - a).dot(d).clamp(0.0, a.distance(c));
            for (i, l) in e.lanes.iter().enumerate() {
                let dir = if l.forward { d } else { -d };
                if !matches!(l.kind, LaneKind::Drive | LaneKind::Bus) || dir.dot(ahead) < 0.8 {
                    continue;
                }
                let q = on - d.perp() * e.lane_offset(i) as f64;
                let far = q.distance(p) + 40.0 * (1.0 - dir.dot(ahead));
                if best.is_none_or(|b| far < b.0) {
                    best = Some((far, q, dir, w[0][2] as f64));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}
