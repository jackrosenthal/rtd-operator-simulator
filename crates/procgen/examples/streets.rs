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
use rtd_core::pack;
use rtd_core::world::{EdgeIx, LaneKind, RoadGraph, Tile};
use rtd_procgen::{Placed, TileInput, ground, paint::GroundMaterials};
use rtd_render::*;
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::{street, xy};

#[derive(Parser)]
struct Args {
    /// Names from `PLACES`, or `lat,lon,heading`.  Headings are degrees
    /// clockwise from north, and the camera moves to the closest lane.
    #[arg(long, required = true, allow_hyphen_values = true)]
    place: Vec<String>,
    /// `driver`, `above`, `plan`, or `low`.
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
    #[arg(long)]
    night: bool,
    #[arg(long)]
    wet: bool,
    #[arg(long)]
    snow: bool,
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
    (
        "hampden-parker",
        "East Hampden Avenue",
        "South Parker Road",
        90.0,
    ),
    ("stout-18th", "Stout Street", "18th Street", 45.0),
];

fn main() -> Result<()> {
    let args = Args::parse();
    let dir = pack::data_dir();
    let roads = Arc::new(pack::load(&dir.join("pack/roads.bin"))?);
    let rails = Arc::new(pack::load(&dir.join("pack/rails.bin"))?);
    let horizon = Arc::new(pack::load(&dir.join("pack/horizon.bin"))?);
    let builder = SurfaceBuilder::new(roads, rails).with_horizon(horizon);
    let mut renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::High));
    let up = renderer.uploader().clone();
    let materials = GroundMaterials::new(&up);

    for place in &args.place {
        let (name, near, heading) = find(place, &builder.roads)?;
        let turn = (90.0 - heading).to_radians();
        let ahead = DVec2::from_angle(turn);
        // Stand back from the junction, in the lane.
        let start = near - ahead * 32.0 + ahead * args.forward;
        let (at, ahead) = lane(&builder, start, ahead).unwrap_or((start, ahead));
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
                at.clamp(o, o + TILE_SIZE).distance(at) < args.radius
            })
            .collect();
        let t = Instant::now();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
        let built: Vec<(Tile, _, Vec<Placed>)> = pool.install(|| {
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
                    let placed = ground::build(&input, &builder, &materials);
                    Some((tile, surface, placed))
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
        let ground = surface(at, built.first().map_or(1600.0, |b| b.0.terrain[0] as f64))
            .with_context(|| format!("{name} has no ground; is the tile in the pack?"))?;

        let mut scene = Scene::new();
        scene.environment.unix_time = utc(2026, 9, 21, if args.night { 28.0 } else { 16.5 });
        if args.wet {
            scene.environment.weather = Weather::raining(0.5);
        }
        if args.snow {
            scene.environment.weather = Weather::snowing(0.2);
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
        renderer.flush_uploads();
        let eye = at.extend(ground.z);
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
                "{}: {} draws, {} triangles",
                path.display(),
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
    let v: Vec<f64> = place
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .with_context(|| format!("no place called {place}"))?;
    anyhow::ensure!(v.len() == 3, "expected lat,lon,heading");
    Ok(("custom".into(), project(v[0], v[1]), v[2]))
}

/// Middle of the closest lane that runs roughly along `ahead`, and the lane's
/// direction there.
fn lane(b: &SurfaceBuilder, p: DVec2, ahead: DVec2) -> Option<(DVec2, DVec2)> {
    let mut best: Option<(f64, DVec2, DVec2)> = None;
    for ix in b.edges_within(p - 50.0, p + 50.0) {
        let e = &b.roads.edges[ix.ix()];
        if !street(e.class) || e.tunnel {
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
                    best = Some((far, q, dir));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
