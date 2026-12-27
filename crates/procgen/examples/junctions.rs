//! Counts faults of junctions over the whole map: lines, crosswalks, ramps, and
//! the poles beside them.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3, Vec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::network::Network;
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{
    Control, EdgeIx, JunctionIx, RailGraph, RoadClass, RoadEdge, RoadGraph, Tile,
};
use rtd_procgen::TileInput;
use rtd_procgen::drape::Drape;
use rtd_procgen::facades::Detail;
use rtd_procgen::markings::{self, Painter, Plan};
use rtd_procgen::paint::GroundMaterials;
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_render::{MeshData, MeshHandle, Uploader};
use rtd_world::surface::ribbon::{Drift, Ribbon, street, xy};
use rtd_world::surface::{Ground, SurfaceBuilder, TileSurface};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    /// Only within `--radius` meters of `lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value_t = 250.0)]
    radius: f64,
    /// How many of the worst places to list.
    #[arg(long, default_value_t = 20)]
    list: usize,
}

/// Square meters of one link's lines.
#[derive(Clone, Copy, Default)]
struct Lines {
    /// On the pavement of a street which the link joins.
    astray: f64,
    yellow: f64,
}

/// A street near a link.
struct Near {
    r: Ribbon,
    drift: Drift,
    e: EdgeIx,
}

impl Near {
    fn covers(&self, g: &RoadGraph, p: DVec2) -> bool {
        (1..self.r.p.len()).any(|k| {
            let (a, d) = (self.r.p[k - 1], self.r.p[k] - self.r.p[k - 1]);
            let t = (p - a).dot(d) / d.length_squared().max(1e-9);
            let s = self.r.s[k - 1] + t * d.length();
            // Lines which end at the edge of the street are right.
            let half = self.drift.half(&g.edges[self.e.ix()], s) - 0.5;
            (0.0..=1.0).contains(&t) && p.distance(a + d * t) < half
        })
    }
}

/// Streets which a turn lane or a ramp joins at an intersection.
fn joins(e: &RoadEdge) -> bool {
    street(e.class) && !e.link && e.class != RoadClass::Motorway
}

/// Paint of the links on a tile.
fn links(
    b: &SurfaceBuilder,
    id: TileId,
    m: &GroundMaterials,
    surface: &TileSurface,
) -> Vec<(u32, Lines)> {
    let g = &*b.roads;
    let origin = id.origin();
    let mut plan = Plan::new(b, origin);
    let edges = std::mem::take(&mut plan.edges);
    let link = |e: &EdgeIx| {
        let e = &g.edges[e.ix()];
        let one_way = e.lanes.iter().all(|l| l.forward == e.lanes[0].forward);
        e.link && one_way && street(e.class)
    };
    if !edges.iter().any(link) {
        return Vec::new();
    }
    plan.crosswalks.clear();
    let mut out = Vec::new();
    for sheet in &surface.sheets {
        let drape = Drape::new(sheet);
        let mut paint = |edges: Vec<EdgeIx>| {
            plan.edges = edges;
            let mut mesh = MeshData::default();
            let mut painter = Painter {
                drape: &drape,
                out: &mut mesh,
            };
            markings::paint(&mut painter, b, &plan, sheet.part, false, m);
            mesh
        };
        let common = paint(Vec::new()).indices.len();
        for &ix in edges
            .iter()
            .filter(|e| link(e) && b.part(**e) == sheet.part)
        {
            let mesh = paint(vec![ix]);
            if mesh.indices.len() == common {
                continue;
            }
            let points = || g.edges[ix.ix()].points.iter().map(|p| xy(*p));
            let lo = points().reduce(DVec2::min).unwrap_or_default() - 20.0;
            let hi = points().reduce(DVec2::max).unwrap_or_default() + 20.0;
            let near: Vec<Near> = b
                .edges_within(lo, hi)
                .into_iter()
                .filter(|&o| {
                    let e = &g.edges[o.ix()];
                    joins(e) && b.part(o) == sheet.part
                })
                .map(|e| {
                    let drift = b.drift(e);
                    let r = Ribbon::new(g, e, origin, &drift, |_| false);
                    Near { r, drift, e }
                })
                .collect();
            let mut lines = Lines::default();
            for s in &mesh.sections {
                let range = s.indices.start as usize..s.indices.end as usize;
                for t in mesh.indices[range].as_chunks::<3>().0 {
                    let [p, q, r] = t.map(|i| mesh.positions[i as usize].truncate().as_dvec2());
                    let area = (q - p).perp_dot(r - p).abs() / 2.0;
                    let c = (p + q + r) / 3.0;
                    if near.iter().any(|n| n.covers(g, c)) {
                        lines.astray += area;
                    }
                    if s.material == m.yellow || s.material == m.new_yellow {
                        lines.yellow += area;
                    }
                }
            }
            out.push((ix.0, lines));
        }
    }
    out
}

/// A crosswalk, in world meters.
struct Stripes {
    ends: [DVec2; 2],
    along: DVec2,
}

impl Stripes {
    fn middle(&self) -> DVec2 {
        (self.ends[0] + self.ends[1]) / 2.0
    }

    /// Whether some stripes lie on those of another crosswalk.
    fn overlaps(&self, o: &Self) -> bool {
        const HALF: f64 = 1.4;
        let line = |s: &Self| {
            let d = s.ends[1] - s.ends[0];
            (d.normalize_or(s.along.perp()), d.length())
        };
        let ((mine, long), (theirs, far)) = (line(self), line(o));
        let mut points = (0..=long as u32).flat_map(|k| {
            let p = self.ends[0] + mine * f64::from(k);
            [-HALF, 0.0, HALF].map(|d| p + mine.perp() * d)
        });
        points.any(|p| {
            let d = p - o.ends[0];
            (0.0..=far).contains(&d.dot(theirs)) && d.dot(theirs.perp()).abs() < HALF
        })
    }

    /// Whether both cross the same street, with no other street between.
    fn doubles(&self, b: &SurfaceBuilder, o: &Self) -> bool {
        let across = (self.ends[1] - self.ends[0]).normalize_or(self.along.perp());
        let apart = (o.middle() - self.middle()).dot(self.along);
        if self.along.dot(o.along).abs() < 0.9 || !(1.0..25.0).contains(&apart.abs()) {
            return false;
        }
        let span = |s: &Self| {
            let [p, q] = s.ends.map(|e| (e - self.ends[0]).dot(across));
            (p.min(q), p.max(q))
        };
        let (mine, theirs) = (span(self), span(o));
        let (lo, hi) = (mine.0.max(theirs.0), mine.1.min(theirs.1));
        if hi - lo < 2.0 {
            return false;
        }
        let p = self.ends[0] + across * (lo + hi) / 2.0;
        let q = p + self.along * apart;
        let g = &*b.roads;
        let crosses = |a: DVec2, z: DVec2| {
            let (d, e) = (q - p, z - a);
            let k = d.perp_dot(e);
            let (s, t) = ((a - p).perp_dot(e) / k, (a - p).perp_dot(d) / k);
            (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)
        };
        !b.edges_within(p.min(q) - 1.0, p.max(q) + 1.0)
            .into_iter()
            .map(|e| &g.edges[e.ix()])
            .filter(|e| street(e.class) && !e.link)
            .flat_map(|e| e.points.windows(2))
            .map(|w| (xy(w[0]), xy(w[1])))
            .filter(|(a, z)| (z - a).normalize_or_zero().dot(self.along).abs() < 0.7)
            .any(|(a, z)| crosses(a, z))
    }
}

fn stripes(plan: &Plan) -> Vec<Stripes> {
    let all = plan.crosswalks.iter();
    all.map(|c| Stripes {
        ends: c.reached(),
        along: c.along,
    })
    .collect()
}

/// What lies within `reach` meters of a point.
fn around(s: &TileSurface, p: DVec2, z: f64, reach: f64) -> Vec<Ground> {
    let n = (reach / 0.4).ceil() as i32;
    (-n..=n)
        .flat_map(|x| (-n..=n).map(move |y| DVec2::new(x.into(), y.into()) * 0.4))
        .filter(|d| d.length() <= reach)
        .filter_map(|d| s.at(p + d, z, 2.5))
        .map(|h| h.ground)
        .collect()
}

const DOUBLED: &str = "crosswalks which double another on the same leg";
const OVERLAPPING: &str = "crosswalks which overlap another";
const NO_RAMP: &str = "ends of crosswalks at a curb without a ramp";
const NO_WALK: &str = "ramps away from every crosswalk";
const POLES: &str = "signal poles on the street, a curb, or a ramp";
const STRIPED: &str = "signal poles within 1 m of the end of a crosswalk";
const CABINETS: &str = "signal cabinets not on level walk or lawn";
const LAMPS: &str = "street lamps within 8 m of a signal pole";

struct Scene<'a> {
    library: &'a Library,
    streets: &'a Streets,
    service: &'a Service,
    names: &'a Mutex<HashMap<MeshHandle, String>>,
}

fn faults(b: &SurfaceBuilder, scene: &Scene, input: &TileInput) -> Vec<(&'static str, DVec2)> {
    let origin = input.tile.id.origin();
    let here = |p: DVec2| TileId::containing(p) == input.tile.id;
    let all = stripes(&Plan::new(b, origin));
    let g = &*b.roads;
    let height = |p: DVec2| {
        let near = b.edges_within(p - 20.0, p + 20.0).into_iter();
        near.map(|e| &g.edges[e.ix()])
            .filter(|e| street(e.class) && !e.bridge && !e.tunnel)
            .flat_map(|e| &e.points)
            .min_by(|a, b| xy(**a).distance(p).total_cmp(&xy(**b).distance(p)))
            .map(|p| f64::from(p[2]))
    };
    let mut out = Vec::new();
    for (i, c) in all.iter().enumerate().filter(|(_, c)| here(c.middle())) {
        let mut others = all.iter().enumerate();
        if others.any(|(k, o)| k != i && c.doubles(b, o)) {
            out.push((DOUBLED, c.middle()));
        }
        let mut others = all.iter().enumerate();
        if others.any(|(k, o)| k != i && c.overlaps(o)) {
            out.push((OVERLAPPING, c.middle()));
        }
        let Some(z) = height(c.middle()) else {
            continue;
        };
        for p in c.ends.into_iter().filter(|p| here(*p)) {
            let ground = around(input.surface, p, z, 2.6);
            let has = |k: &[Ground]| ground.iter().any(|g| k.contains(g));
            let median = ground.iter().any(|g| matches!(g, Ground::Median { .. }));
            let ramp = has(&[Ground::CurbRamp, Ground::Tactile]);
            if has(&[Ground::CurbTop]) && !median && !ramp {
                out.push((NO_RAMP, p));
            }
        }
    }
    let mut pads: Vec<DVec2> = Vec::new();
    for s in input.surface.sheets.iter().filter(|s| s.part == 0) {
        for t in s.triangles.iter().filter(|t| t.ground == Ground::Tactile) {
            let c = t.v.map(|i| s.positions[i as usize].truncate().as_dvec2());
            let c = (c[0] + c[1] + c[2]) / 3.0 + origin;
            if pads.iter().all(|p| p.distance(c) > 2.0) {
                pads.push(c);
            }
        }
    }
    let lonely = pads.iter().filter(|p| {
        let mut ends = all.iter().flat_map(|c| c.ends);
        !ends.any(|e| e.distance(**p) < 5.0)
    });
    out.extend(lonely.map(|p| (NO_WALK, *p)));

    let props = props::build(
        scene.library,
        scene.streets,
        scene.service,
        input,
        Detail::Middle,
    );
    let name = |mesh| {
        let mut names = scene.names.lock().unwrap();
        let new = || scene.library.model(mesh).map_or(String::new(), |m| m.0);
        names.entry(mesh).or_insert_with(new).clone()
    };
    let (mut feet, mut lamps) = (Vec::new(), Vec::new());
    for i in &props.instances {
        let (at, turn) = (i.transform.position, i.transform.rotation);
        let facing = (turn * Vec3::X).as_dvec3();
        let name = name(i.mesh);
        let ground = |p: DVec3, reach| input.surface.at(p.truncate(), p.z, reach);
        if name.starts_with("Head") {
            // The low head hangs on the pole, 3.6 m up.
            let foot = at - facing * 0.34 - DVec3::Z * 3.6;
            let Some(h) = ground(foot, 0.5) else { continue };
            feet.push(foot.truncate());
            if h.ground.street() || matches!(h.ground, Ground::CurbRamp | Ground::Tactile) {
                out.push((POLES, foot.truncate()));
            }
            let mut ends = all.iter().flat_map(|c| c.ends);
            if ends.any(|e| e.distance(foot.truncate()) < 1.0) {
                out.push((STRIPED, foot.truncate()));
            }
        } else if name == "CabinetTall" {
            let corners = [(0.35, 0.5), (0.35, -0.5), (-0.35, 0.5), (-0.35, -0.5)];
            let hits = corners.map(|(x, y)| {
                let p = at + facing * x + facing.cross(DVec3::Z) * y;
                ground(p, 2.0).filter(|h| !h.ground.street())
            });
            let z: Vec<f64> = hits.iter().flatten().map(|h| h.z).collect();
            let level = z.iter().all(|a| z.iter().all(|b| (a - b).abs() < 0.15));
            if z.len() < 4 || !level {
                out.push((CABINETS, at.truncate()));
            }
        } else if ["Cobra", "Slim", "Swept", "HighwayLight"]
            .iter()
            .any(|n| name.starts_with(n))
        {
            lamps.push(at.truncate());
        }
    }
    let beside = |p: &DVec2| feet.iter().any(|f| f.distance(*p) < 8.0);
    out.extend(lamps.into_iter().filter(beside).map(|p| (LAMPS, p)));
    out
}

fn main() -> Result<()> {
    let args = Args::parse();
    let load = |name: &str| args.data.dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&load("rails.bin"))?);
    let center = match args.at[..] {
        [lat, lon] => Some(geo::project(lat, lon)),
        _ => None,
    };
    let within = |p: DVec2| center.is_none_or(|c| c.distance(p) < args.radius);
    let signal = |j: JunctionIx| roads.junctions[j.ix()].control == Control::Signal;
    let mut ids: Vec<TileId> = roads
        .edges
        .iter()
        .filter(|e| e.link && street(e.class))
        .flat_map(|e| e.points.iter().map(|p| xy(*p)))
        .chain(
            roads
                .nodes
                .iter()
                .filter(|n| n.crosswalk || n.junction.is_some_and(signal))
                .map(|n| xy(n.pos)),
        )
        .filter(|p| within(*p))
        .map(TileId::containing)
        .collect();
    ids.sort_by_key(|i| (i.x, i.y));
    ids.dedup();
    let net: Network = pack::load(&load("network.bin"))?;
    let up = Uploader::default();
    let materials = GroundMaterials::new(&up);
    let library = Library::new(Palette::new(&up), 172);
    let (streets, service) = (Streets::new(&roads, &rails), Service::new(&net));
    let scene = Scene {
        library: &library,
        streets: &streets,
        service: &service,
        names: &Mutex::default(),
    };
    let surfaces = SurfaceBuilder::new(roads.clone(), rails.clone()).with_stored(&args.data.dir);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    type Found = (Vec<(u32, Lines)>, Vec<(&'static str, DVec2)>);
    let found: Vec<Found> = pool.install(|| {
        ids.par_iter()
            .filter_map(|id| {
                let tile = pack::load::<Tile>(&pack::tile_path(&args.data.dir, *id));
                let mut tile = tile.ok()?;
                rtd_world::correct(&mut tile);
                let surface = surfaces.build(&tile);
                let input = TileInput {
                    tile: &tile,
                    roads: &roads,
                    rails: &rails,
                    surface: &surface,
                };
                let lines = links(&surfaces, *id, &materials, &surface);
                Some((lines, faults(&surfaces, &scene, &input)))
            })
            .collect()
    });
    let (found, faults): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let mut kinds: BTreeMap<&str, Vec<DVec2>> = BTreeMap::new();
    for (kind, p) in faults.into_iter().flatten().filter(|f| within(f.1)) {
        kinds.entry(kind).or_default().push(p);
    }
    for (kind, places) in &kinds {
        // Junctions within 60 m.
        let near = |p: &DVec2| {
            let at = |j: usize| {
                let [x, y, _] = roads.junctions[j].center.map(f64::from);
                DVec2::new(x, y)
            };
            let all = 0..roads.junctions.len();
            all.min_by(|&a, &b| at(a).distance(*p).total_cmp(&at(b).distance(*p)))
                .filter(|&j| at(j).distance(*p) < 60.0)
        };
        let junctions: std::collections::BTreeSet<usize> = places.iter().filter_map(near).collect();
        println!("{} {kind}, at {} junctions", places.len(), junctions.len());
        for p in places
            .iter()
            .step_by(places.len().div_ceil(args.list.max(1)))
        {
            let (lat, lon) = geo::unproject(*p);
            println!("    {lat:.6},{lon:.6}");
        }
    }
    let mut all: BTreeMap<u32, Lines> = BTreeMap::new();
    for (e, l) in found.into_iter().flatten() {
        let sum = all.entry(e).or_default();
        sum.astray += l.astray;
        sum.yellow += l.yellow;
    }
    // Meters of a line 12 cm wide.
    let meters = |area: f64| area / 0.12;
    let astray = all.values().filter(|l| meters(l.astray) > 1.0).count();
    let sum: f64 = all.values().map(|l| meters(l.astray)).sum();
    let meets = |e: &u32| {
        let e = &roads.edges[*e as usize];
        [e.from, e.to].iter().any(|n| {
            let mut edges = roads.nodes[n.ix()].edges.iter();
            edges.any(|o| joins(&roads.edges[o.ix()]))
        })
    };
    let yellow = |(e, l): &(&u32, &Lines)| meets(e) && meters(l.yellow) > 1.0;
    let yellow = all.iter().filter(yellow).count();
    println!("{} links with lines", all.len());
    println!("{astray} with lines out in a street, {sum:.0} m in all");
    println!("{yellow} which meet a street with a yellow line");
    let mut worst: Vec<_> = all.iter().collect();
    worst.sort_by(|a, b| b.1.astray.total_cmp(&a.1.astray));
    for (e, l) in worst.into_iter().take(args.list) {
        let points = &roads.edges[*e as usize].points;
        let (lat, lon) = geo::unproject(xy(points[points.len() / 2]));
        println!(
            "{lat:.6},{lon:.6} edge {e}: {:.0} m in a street, {:.0} m yellow",
            meters(l.astray),
            meters(l.yellow)
        );
    }
    Ok(())
}
