//! Lists the places where a bus on a route would drive through a building, a
//! station, or furniture, or off the pavement.  With `--trains`, lists what
//! stands in the way of trains, and the crossing gates which guard no road.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3, Quat, Vec2, Vec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::network::Mode;
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{RailGraph, RoadGraph, Tile};
use rtd_procgen::facades::Detail;
use rtd_procgen::kit::{Builder, contains, edge_distance, ring};
use rtd_procgen::paint::GroundMaterials;
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{TileInput, buildings, ground, landmarks, parking};
use rtd_render::{MeshData, MeshHandle, Surface, Uploader};
use rtd_schedule::Schedule;
use rtd_traffic::Curbs;
use rtd_world::surface::{Ground, SurfaceBuilder, TileSurface};

#[path = "clear/trains.rs"]
mod trains;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    /// Only within `--radius` meters of `lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value_t = 250.0)]
    radius: f64,
    /// Only near stations and gates of buses.
    #[arg(long)]
    stations: bool,
    /// Trains instead of buses, in a table with a row for each place.
    #[arg(long)]
    trains: bool,
}

/// Half the width of a bus, and heights above the road of the lines tested.
const HALF: f64 = 1.25;
const HEIGHTS: [f64; 3] = [0.7, 1.9, 3.1];
/// Meters from a gate which belong to a station.
const STATION: f64 = 120.0;

struct Sample {
    from: DVec3,
    to: DVec3,
    route: String,
    mode: Mode,
    /// Meters which a train takes up to the left and right of the track.
    sides: [f64; 2],
}

/// Corners, and what the triangle belongs to.
type Triangle<'a> = ([DVec3; 3], &'a str);

/// Triangles by 4 m cell.
#[derive(Default)]
struct Solid<'a>(HashMap<(i32, i32), Vec<Triangle<'a>>>);

/// Name, nearest model, and corners of furniture.
type Models = Mutex<HashMap<MeshHandle, Option<Arc<(String, MeshData)>>>>;

fn cell(v: f64) -> i32 {
    (v / 4.0).floor() as i32
}

impl<'a> Solid<'a> {
    fn add(&mut self, name: &'a str, m: &MeshData, place: impl Fn(Vec3) -> DVec3) {
        for t in m.indices.as_chunks::<3>().0 {
            self.triangle(name, t.map(|i| place(m.positions[i as usize])));
        }
    }

    fn triangle(&mut self, name: &'a str, t: [DVec3; 3]) {
        let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        for x in cell(lo.x)..=cell(hi.x) {
            for y in cell(lo.y)..=cell(hi.y) {
                self.0.entry((x, y)).or_default().push((t, name));
            }
        }
    }

    /// Name and place of a corner inside the box which half a bus's width
    /// sweeps from `a` to `b`, for posts too thin for lines to meet.
    fn inside(&self, a: DVec3, b: DVec3, low: f64, high: f64) -> Option<(&'a str, DVec3)> {
        let along = (b - a).truncate();
        let n = along.length_squared();
        let m = (a + b) / 2.0;
        let cells = [-HALF, HALF].map(|d| [cell(m.x + d), cell(m.y + d)]);
        let cells = (cells[0][0]..=cells[1][0])
            .flat_map(|x| (cells[0][1]..=cells[1][1]).map(move |y| (x, y)));
        cells
            .filter_map(|c| self.0.get(&c))
            .flatten()
            .find_map(|(t, name)| {
                let q = t.iter().find(|q| {
                    let d = (**q - a).truncate();
                    let k = d.dot(along) / n;
                    (low..high).contains(&(q.z - a.z))
                        && (0.0..=1.0).contains(&k)
                        && (d - along * k).length() < HALF
                })?;
                Some((*name, *q))
            })
    }

    /// Name and place of what a line meets.
    fn hit(&self, a: DVec3, b: DVec3) -> Option<(&'a str, DVec3)> {
        let m = (a + b) / 2.0;
        let near = self.0.get(&(cell(m.x), cell(m.y)))?;
        near.iter()
            .find_map(|(t, name)| Some((*name, a.lerp(b, crosses(a, b, t)?))))
    }
}

/// How far along a segment passes through a triangle, 0 to 1.
fn crosses(a: DVec3, b: DVec3, [p, q, r]: &[DVec3; 3]) -> Option<f64> {
    let (d, u, v) = (b - a, q - p, r - p);
    let h = d.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = a - p;
    let x = s.dot(h) / det;
    let k = s.cross(u);
    let y = d.dot(k) / det;
    let t = v.dot(k) / det;
    (x >= 0.0 && y >= 0.0 && x + y <= 1.0 && (0.0..=1.0).contains(&t)).then_some(t)
}

fn main() -> Result<()> {
    let args = Args::parse();
    let load = |name: &str| args.data.dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&load("rails.bin"))?);
    let schedule = Schedule::load(&args.data.dir)?;
    let net = &schedule.net;
    let center = match args.at[..] {
        [lat, lon] => Some(geo::project(lat, lon)),
        _ => None,
    };
    let buses = net.patterns.iter();
    let served: BTreeSet<u32> = buses
        .filter(|p| net.routes[p.route.ix()].mode == Mode::Bus)
        .flat_map(|p| p.stops.iter().map(|s| s.stop.0))
        .collect();
    let gates: Vec<(DVec2, &str)> = served
        .iter()
        .map(|&i| &net.stops[i as usize])
        .filter(|s| s.gate.is_some() || s.parent.is_some())
        .map(|s| (DVec2::new(s.pos[0].into(), s.pos[1].into()), &*s.name))
        .collect();
    let mut tiles: HashMap<TileId, Vec<Sample>> = HashMap::new();
    let mut seen = BTreeSet::new();
    for p in &net.patterns {
        let route = &net.routes[p.route.ix()];
        if route.mode != Mode::Bus || !seen.insert((p.shape.0, p.route.0)) {
            continue;
        }
        for w in net.shapes[p.shape.ix()].path.windows(2) {
            let [a, b] = [w[0], w[1]].map(|q| Vec3::from(q).as_dvec3());
            let n = a.distance(b).ceil().max(1.0);
            for i in 0..n as usize {
                let at = |i: usize| a.lerp(b, i as f64 / n);
                let q = at(i);
                let near = |g: &(DVec2, &str)| g.0.distance(q.truncate()) < STATION;
                if center.is_none_or(|c| c.distance(q.truncate()) < args.radius)
                    && (!args.stations || gates.iter().any(near))
                {
                    let id = TileId::containing(q.truncate());
                    tiles.entry(id).or_default().push(Sample {
                        from: q,
                        to: at(i + 1),
                        route: route.short_name.clone(),
                        mode: Mode::Bus,
                        sides: [HALF; 2],
                    });
                }
            }
        }
    }
    if args.trains {
        let near = |p: DVec2| center.is_none_or(|c| c.distance(p) < args.radius);
        tiles = trains::samples(net, &rails, near);
    }
    let up = Uploader::default();
    let paint = GroundMaterials::new(&up);
    let palette = Palette::new(&up);
    let materials = landmarks::Materials::new(&up, &palette);
    let library = Library::new(palette, 172);
    let streets = Streets::new(&roads, &rails);
    let mut service = Service::new(net);
    service.limits.clone_from(&schedule.posted(&rails).signs);
    let surfaces = SurfaceBuilder::new(roads.clone(), rails.clone()).with_stored(&args.data.dir);
    let surfaces = surfaces.with_horizon(Arc::new(pack::load(&load("horizon.bin"))?));
    let curbs = Curbs::new(roads.clone(), net);
    let models = Models::default();
    let model = |mesh| {
        let mut m = models.lock().unwrap();
        m.entry(mesh)
            .or_insert_with(|| library.model(mesh).map(Arc::new))
            .clone()
    };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let found: Vec<Vec<String>> = pool.install(|| {
        tiles
            .par_iter()
            .map(|(id, samples)| {
                let Ok(mut tile) = pack::load::<Tile>(&pack::tile_path(&args.data.dir, *id)) else {
                    return vec![];
                };
                rtd_world::correct(&mut tile);
                let surface = surfaces.build(&tile);
                let input = TileInput {
                    tile: &tile,
                    roads: &roads,
                    rails: &rails,
                    surface: &surface,
                };
                let d = Detail::Middle;
                let built = buildings::build(&library.palette, &streets, &input, d);
                let props = props::build(&library, &streets, &service, &input, d);
                let furniture = props.instances.iter();
                let furniture: Vec<_> = furniture
                    .filter_map(|i| Some((model(i.mesh)?, i.transform)))
                    .collect();
                let mut trunk = Builder::new();
                let top = Vec3::Z * 3.0;
                trunk.tube(Surface::Bark, Vec3::ZERO, top, 0.15, 0.15, 6, false);
                let trunk = trunk.finish();
                let mut solid = Solid::default();
                for (m, at) in &furniture {
                    let place = |v: Vec3| at.position + (at.rotation * (v * at.scale)).as_dvec3();
                    solid.add(&m.0, &m.1, place);
                }
                for &i in &props.trees {
                    let tree = &props.instances[i];
                    let (at, scale) = (tree.transform.position, tree.transform.scale);
                    solid.add("tree", &trunk, |v| at + v.as_dvec3());
                    let mut crown = Builder::new();
                    for z in HEIGHTS.map(|h| h as f32) {
                        let width = library.trees.width(tree.mesh, z / scale.z);
                        let [r, x] = width.unwrap_or_default().map(|w| w * scale.x);
                        let [a, b] = [z - 0.1, z + 0.1];
                        // Thicker than a trunk.
                        if r < 0.5 {
                            continue;
                        }
                        if x < 0.6 * r {
                            let [low, high] = [Vec3::new(-r, -r, a), Vec3::new(x, r, b)];
                            crown.cuboid(Surface::Bark, low, high);
                        } else {
                            let [a, b] = [a, b].map(|z| Vec3::Z * z);
                            crown.tube(Surface::Bark, a, b, r, r, 12, false);
                        }
                    }
                    let turn = tree.transform.rotation;
                    solid.add("branches", &crown.finish(), |v| at + (turn * v).as_dvec3());
                }
                let mut car = Builder::new();
                car.cuboid(
                    Surface::Bark,
                    Vec3::new(-2.3, -0.92, 0.0),
                    Vec3::new(2.3, 0.92, 1.4),
                );
                let car = car.finish();
                let low = id.origin();
                let off_routes = curbs.off_routes(net, low, low + geo::TILE_SIZE, parking::ASIDE);
                for s in parking::stalls(&input, &surfaces, &service, off_routes) {
                    let turn = Quat::from_rotation_z(s.heading);
                    solid.add("parked car", &car, |v| (s.at + turn * v).as_dvec3());
                }
                for (name, meshes) in [
                    ("building", &built.meshes),
                    ("fence or station", &props.meshes),
                ] {
                    for m in meshes {
                        solid.add(name, &m.lods[0].mesh, |v| m.origin + v.as_dvec3());
                    }
                }
                for e in landmarks::entries() {
                    if e.plan().distance(id.origin() + geo::TILE_SIZE / 2.0) < 700.0
                        && e.status == landmarks::Status::Modeled
                    {
                        let p = &library.palette;
                        let ground = |q| {
                            let z = f64::from(e.ground);
                            let here = TileId::containing(q) == *id;
                            here.then(|| surface.at(q, z, 9.0).map(|h| h.z as f32))?
                        };
                        let b = landmarks::build(e, p, &materials, 172, &streets, ground);
                        for piece in b.pieces.iter().flat_map(|p| p.first()) {
                            solid.add(&e.id, &piece.mesh, |v| b.origin + v.as_dvec3());
                        }
                    }
                }
                if !args.trains {
                    return report(&tile, samples, &solid, &surface, &gates);
                }
                for s in &surface.sheets {
                    for t in &s.triangles {
                        let corner = |i: u32| {
                            let p = s.positions[i as usize].as_dvec3();
                            p + id.origin().extend(0.0)
                        };
                        solid.triangle(trains::ground(t.ground), t.v.map(corner));
                    }
                }
                let below = ground::build(&input, &surfaces, &paint, d);
                for m in &below {
                    solid.add("structure", &m.lods[0].mesh, |v| m.origin + v.as_dvec3());
                }
                let arms = props.gates.iter().filter_map(|g| {
                    let at = props.instances[g.arm].transform.position;
                    let long = model(props.instances[g.arm].mesh)?;
                    let long = long.1.positions.iter().fold(0.0, |a: f32, p| a.max(p.x));
                    Some((at, (g.down * Vec3::X).truncate(), long))
                });
                let mut found = trains::report(samples, &solid, &net);
                found.extend(trains::gates(arms, &streets, &roads));
                found
            })
            .collect()
    });
    let mut lines: Vec<String> = found.into_iter().flatten().collect();
    lines.sort();
    lines.dedup();
    let gates = lines.iter().filter(|l| l.starts_with("gate:")).count();
    println!("{} places, {gates} gates", lines.len() - gates);
    lines.iter().for_each(|l| println!("{l}"));
    Ok(())
}

fn report(
    tile: &Tile,
    samples: &[Sample],
    solid: &Solid,
    surface: &TileSurface,
    gates: &[(DVec2, &str)],
) -> Vec<String> {
    #[derive(Default)]
    struct Place<'a> {
        at: Vec<DVec3>,
        routes: BTreeSet<&'a str>,
        hits: [usize; 3],
    }
    let mut places: BTreeMap<String, Place> = BTreeMap::new();
    let rings: Vec<Vec<Vec2>> = tile
        .buildings
        .iter()
        .map(|b| ring(&b.footprint.outer))
        .collect();
    for s in samples {
        for u in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let across = (s.to - s.from).truncate().normalize_or_zero().perp();
            let q = s.from.truncate() + across * u * HALF;
            let Some(hit) = surface.at(q, s.from.z, 1.5) else {
                continue;
            };
            if matches!(
                hit.ground,
                Ground::Road(_) | Ground::Gutter | Ground::TrackSlab | Ground::BusPad
            ) {
                continue;
            }
            let c = q / 60.0;
            let key = format!("ground {:?} at {:.0},{:.0}", hit.ground, c.x, c.y);
            let p = places.entry(key).or_default();
            p.at.push(q.extend(hit.z));
            p.routes.insert(&s.route);
            p.hits[0] += 1;
        }
        let side = (s.to - s.from).truncate().normalize_or_zero().perp() * HALF;
        let side = side.extend(0.0);
        for (k, h) in HEIGHTS.into_iter().enumerate() {
            let (a, b) = (s.from + DVec3::Z * h, s.to + DVec3::Z * h);
            let ahead = [-1.0, 0.0, 1.0].map(|u| (a + side * u, b + side * u));
            let mut lines = ahead.into_iter().chain([(a - side, a + side)]);
            let post = || solid.inside(s.from, s.to, h - 0.35, h + 0.4);
            let Some((name, at)) = lines.find_map(|(a, b)| solid.hit(a, b)).or_else(post) else {
                continue;
            };
            let q = at.truncate().as_vec2();
            let near = rings
                .iter()
                .position(|r| contains(r, q) || edge_distance(r, q) < 0.5)
                .map(|i| &tile.buildings[i]);
            let key = match near {
                Some(b) => {
                    let name_ = b.name.as_deref().unwrap_or("unnamed");
                    format!("{name} at {:?} {name_}, {:.0} m tall", b.kind, b.height)
                }
                None => format!("{name} at {:.0},{:.0}", q.x / 60.0, q.y / 60.0),
            };
            let p = places.entry(key).or_default();
            p.at.push(at);
            p.routes.insert(&s.route);
            p.hits[k] += 1;
        }
    }
    places
        .into_iter()
        .map(|(name, p)| {
            let at = p.at[p.at.len() / 2];
            let (lat, lon) = geo::unproject(at.truncate());
            let routes: Vec<&str> = p.routes.into_iter().collect();
            let (hits, z) = (p.hits, at.z);
            let far = |g: &&(DVec2, &str)| g.0.distance(at.truncate());
            let gate = gates.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            let gate = gate.filter(|g| far(g) < STATION + 30.0);
            let gate = gate.map_or(String::new(), |g| format!(" [{}]", g.1));
            format!(
                "{name}: {lat:.6},{lon:.6} z {z:.1}, hits {hits:?},{gate} routes {}",
                routes.join(" ")
            )
        })
        .collect()
}
