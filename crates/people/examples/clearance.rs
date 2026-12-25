//! Looks for people who reach through a vehicle: compares every edge of a
//! person's mesh, and of the bags in hand, with every triangle of the vehicle.

use std::collections::BTreeMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{Affine3A, IVec3, Vec3};
use rayon::prelude::*;
use rtd_core::pack::DataArgs;
use rtd_core::vehicle::{Controls, VehicleSpec, VehicleState};
use rtd_passengers::{ActivityKind as A, BagKind, CLEAR_OF_DOOR, LuggageBay, STANDOFF, at_work};
use rtd_people::*;
use rtd_render::*;
use rtd_vehicles::bus::Detail;
use rtd_vehicles::{Animator, Signals, VehicleModel};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Parser)]
struct Args {
    #[arg(default_value = "mci-d4500ct-3600")]
    vehicle: String,
    /// Poses per second.
    #[arg(long, default_value_t = 10.0)]
    rate: f32,
    /// Heights of the people, in meters.
    #[arg(long, value_delimiter = ',', default_value = "1.50,1.75,1.95")]
    tall: Vec<f32>,
    /// People of each height.
    #[arg(long, default_value_t = 3)]
    people: u64,
    /// Print how far each part reaches toward the vehicle, and how high.
    #[arg(long)]
    trace: bool,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

/// Triangles in cells, with the node which each belongs to.
struct Solid {
    triangles: Vec<([Vec3; 3], u32)>,
    cells: FxHashMap<IVec3, Vec<u32>>,
}

const CELL: f32 = 0.08;

fn cells(points: &[Vec3]) -> impl Iterator<Item = IVec3> + use<> {
    let low = points.iter().copied().reduce(Vec3::min).unwrap_or_default();
    let high = points.iter().copied().reduce(Vec3::max).unwrap_or_default();
    let (a, b) = ((low / CELL).floor(), (high / CELL).floor());
    let (a, b) = (a.as_ivec3(), b.as_ivec3());
    (a.x..=b.x).flat_map(move |x| {
        (a.y..=b.y).flat_map(move |y| (a.z..=b.z).map(move |z| IVec3::new(x, y, z)))
    })
}

impl Solid {
    fn new(model: &VehicleModel, state: &VehicleState, near: impl Fn(Vec3) -> bool) -> Self {
        let mut animator = Animator::new(model);
        let pose = animator.update(model, state, &Controls::default(), &Signals::default(), 0.0);
        let mut triangles = Vec::new();
        for (i, (node, at)) in model.nodes.iter().zip(pose.world(model)).enumerate() {
            let Some((_, mesh)) = node.meshes.iter().min_by_key(|m| m.0) else {
                continue;
            };
            for t in mesh.indices.as_chunks::<3>().0 {
                let t = t.map(|k| at.transform_point3(mesh.positions[k as usize]));
                if t.iter().any(|p| near(*p)) {
                    triangles.push((t, i as u32));
                }
            }
        }
        let mut grid: FxHashMap<IVec3, Vec<u32>> = FxHashMap::default();
        for (i, t) in triangles.iter().enumerate() {
            for c in cells(&t.0) {
                grid.entry(c).or_default().push(i as u32);
            }
        }
        Self {
            triangles,
            cells: grid,
        }
    }

    /// Nodes which the way from `a` to `b` passes through.
    fn crossed(&self, a: Vec3, b: Vec3) -> Option<(u32, Vec3)> {
        cells(&[a, b]).find_map(|c| {
            self.cells.get(&c)?.iter().find_map(|&i| {
                let (t, node) = self.triangles[i as usize];
                Some((node, crossing(a, b, t)?))
            })
        })
    }
}

fn crossing(a: Vec3, b: Vec3, [p, q, r]: [Vec3; 3]) -> Option<Vec3> {
    let (d, e, f) = (b - a, q - p, r - p);
    let h = d.cross(f);
    let k = e.dot(h);
    if k.abs() < 1e-12 {
        return None;
    }
    let s = a - p;
    let u = s.dot(h) / k;
    let n = s.cross(e);
    let v = d.dot(n) / k;
    let t = f.dot(n) / k;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)).then(|| a + d * t)
}

fn edges(mesh: &MeshData) -> Vec<[u32; 2]> {
    let all: FxHashSet<[u32; 2]> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
        .map(|[a, b]| [a.min(b), a.max(b)])
        .collect();
    all.into_iter().collect()
}

fn part(joint: usize) -> &'static str {
    let Some(&bone) = Bone::ALL.get(joint) else {
        return "backpack";
    };
    let name = format!("{bone:?}");
    let starts = |list: &[&str]| list.iter().any(|s| name.starts_with(s));
    if starts(&["Neck", "Head", "Jaw", "Eye"]) {
        "head"
    } else if starts(&["Pelvis", "Spine", "Chest", "Clavicle"]) {
        "torso"
    } else if starts(&["UpperArm"]) {
        "upper arm"
    } else if starts(&["Thigh", "Calf"]) {
        "leg"
    } else if starts(&["Foot", "Toes"]) {
        "foot"
    } else {
        "hand"
    }
}

/// A piece of a prop: the pivot, the mesh, and the edges.
type Shape = (Vec3, MeshData, Vec<[u32; 2]>);

/// One person's mesh, ready to compare.
struct Figure {
    character: Arc<Character>,
    edges: Vec<[u32; 2]>,
    props: FxHashMap<String, Vec<Shape>>,
}

/// Where a part passes through a node: when, how often, and how far.
#[derive(Clone, Copy, Debug)]
struct Hit {
    first: f32,
    last: f32,
    low: Vec3,
    high: Vec3,
}

type Hits = BTreeMap<(String, String), Hit>;

impl Figure {
    fn new(tailor: &Tailor, tall: f32, warmth: f32, seed: u64) -> Result<Self> {
        let mut looks = Appearance::seeded(seed, Kind::Operator, warmth);
        looks.body.mass *= (tall / looks.body.height).powi(2);
        looks.body.height = tall;
        let character = Arc::new(tailor.make(&looks));
        let mesh = character.shape.as_ref().context("no mesh")?;
        Ok(Self {
            edges: edges(mesh),
            character,
            props: FxHashMap::default(),
        })
    }

    fn add_prop(&mut self, tailor: &Tailor, prop: Prop) {
        let shape = tailor.prop_shape(prop).into_iter();
        let shape = shape.map(|(pivot, m)| {
            let e = edges(&m);
            (pivot, m, e)
        });
        self.props.insert(format!("{prop:?}"), shape.collect());
    }

    /// Adds what `actor` passes through at `time`.  `to` turns the world into
    /// the vehicle's axes.
    fn compare(
        &self,
        actor: &Actor,
        solid: &Solid,
        model: &VehicleModel,
        time: f32,
        hits: &mut Hits,
    ) -> BTreeMap<&'static str, [f32; 2]> {
        let mut reach = BTreeMap::new();
        let place = |t: Transform| {
            Affine3A::from_scale_rotation_translation(t.scale, t.rotation, t.position.as_vec3())
        };
        let body = place(actor.transform());
        let mut note = |what: &str, a: Vec3, b: Vec3| {
            if let Some((node, at)) = solid.crossed(a, b) {
                let key = (what.to_owned(), model.nodes[node as usize].name.clone());
                let h = hits.entry(key).or_insert(Hit {
                    first: time,
                    last: time,
                    low: at,
                    high: at,
                });
                h.last = time;
                h.low = h.low.min(at);
                h.high = h.high.max(at);
            }
        };
        let mesh = self.character.shape.as_ref().unwrap();
        let skin = mesh.skin.as_ref().unwrap();
        let palette = actor.palette();
        let points: Vec<Vec3> = (0..mesh.positions.len())
            .map(|v| {
                let p = mesh.positions[v];
                let sum = (0..4).fold(Vec3::ZERO, |sum, k| {
                    let w = f32::from(skin.weights[v][k]) / 255.0;
                    let j = usize::from(skin.joints[v][k]);
                    let joint = palette.get(j).unwrap_or(&palette[Bone::Chest as usize]);
                    sum + joint.transform_point3(p) * w
                });
                body.transform_point3(sum)
            })
            .collect();
        for &[a, b] in &self.edges {
            let (a, b) = (a as usize, b as usize);
            let k = (0..4).max_by_key(|&k| skin.weights[a][k]).unwrap();
            let what = part(usize::from(skin.joints[a][k]));
            note(what, points[a], points[b]);
            let r = reach.entry(what).or_insert([f32::MIN; 2]);
            *r = [r[0].max(points[a].y), r[1].max(points[a].z)];
        }
        for (prop, at) in actor.props() {
            let Some(shape) = self.props.get(&format!("{prop:?}")) else {
                continue;
            };
            let at = body * place(at);
            for (pivot, mesh, edges) in shape {
                let p = |i: u32| at.transform_point3(mesh.positions[i as usize] + *pivot);
                for &[a, b] in edges {
                    note("bag", p(a), p(b));
                }
            }
        }
        reach
    }
}

fn main() -> Result<()> {
    let a = Args::parse();
    let renderer = Renderer::new(
        Gpu::headless(&a.gpu)?,
        Settings::new(Quality::Low),
        &a.data.dir,
    );
    let mut tailor = Tailor::new(renderer.uploader(), &a.data.dir)?;
    tailor.keep = true;
    let spec: VehicleSpec = rtd_core::assets::load(&format!("vehicles/{}.toml", a.vehicle))?;
    let model = rtd_vehicles::build(&spec, 0, Detail::Player);
    let state = |open: f32| VehicleState {
        doors: vec![1.0; spec.doors.len()],
        luggage_doors: vec![open; spec.luggage_doors.len()],
        ..Default::default()
    };
    let bay = model.interior.bays.first().context("no luggage bays")?;
    let sill = bay.sill;
    let near = |p: Vec3| (p.x - sill.x).abs() < 3.0 && p.y < sill.y + 2.5;
    let solid = Solid::new(&model, &state(1.0), near);
    let bags = [
        (BagKind::Skis, [1700, 110, 90]),
        (BagKind::Snowboard, [1550, 290, 60]),
        (BagKind::SkiBag, [1850, 300, 150]),
        (BagKind::Checked, [460, 280, 700]),
        (BagKind::Duffel, [720, 330, 330]),
    ];
    // The road, and a curb.
    let who: Vec<(f32, u64)> = a
        .tall
        .iter()
        .flat_map(|&tall| (0..a.people).map(move |n| (tall, n)))
        .collect();
    let cases: Vec<_> = (0..who.len())
        .flat_map(|i| [0.0, 0.15].map(|ground| (i, ground)))
        .flat_map(|(i, ground)| bags.map(|(kind, size)| (i, ground, kind, size)))
        .flat_map(|(i, g, k, s)| {
            [A::PickUpBag, A::StowBag, A::RetrieveBag, A::SetDownBag].map(|act| (i, g, k, s, act))
        })
        .collect();
    let figures = who.iter().map(|&(tall, n)| {
        let warmth = [0.8, 0.2, 0.6][n as usize % 3];
        let mut f = Figure::new(&tailor, tall, warmth, 40 + (tall * 100.0) as u64 + n)?;
        for (kind, size) in bags {
            f.add_prop(&tailor, bag(kind, size));
        }
        Ok(f)
    });
    let figures: Vec<Figure> = figures.collect::<Result<_>>()?;
    let lines: Vec<String> = cases
        .par_iter()
        .map(|&(i, ground, kind, size, act)| {
            let (tall, n) = who[i];
            let figure = &figures[i];
            let mut actor = Actor::new(figure.character.clone(), 3);
            let mut stage = Stage::standing(Transform::default());
            // Beside the opening, a long bag lies behind, and a case ahead.
            let long = size[0] > 1000;
            let (x, out) = match act {
                A::PickUpBag | A::SetDownBag if long => (-1.55, 1.35 + STANDOFF),
                A::PickUpBag | A::SetDownBag => (1.15, 1.25 + STANDOFF),
                _ => (0.0, at_work(tall)),
            };
            stage.position = Vec3::new(sill.x + x, sill.y - out, ground);
            stage.facing = FRAC_PI_2;
            stage.target = Some(sill);
            let brings = matches!(act, A::StowBag | A::SetDownBag);
            if brings {
                stage.props = vec![bag(kind, size)];
            }
            let mut hits = Hits::new();
            let mut out = format!("{tall:.2} m, person {n}, ground {ground:.2}, {act:?} {kind:?}\n");
            let lifts = matches!(act, A::StowBag | A::RetrieveBag);
            let (dt, time) = (1.0 / 60.0, if lifts { 5.0 } else { 1.3 });
            let every = (60.0 / a.rate).round().max(1.0) as usize;
            for k in 0..60 * 8 {
                let t = k as f32 * dt - 2.0;
                (stage.activity, stage.elapsed, stage.duration) = match t {
                    ..0.0 => (A::WaitAtBay, t + 2.0, None),
                    t if t < time => (act, t, Some(time)),
                    _ => (A::WaitAtBay, t - time, None),
                };
                if t > 0.0 && !brings {
                    stage.props = vec![bag(kind, size)];
                }
                if t > time && brings {
                    stage.props.clear();
                }
                actor.update(&stage, &|_| ground, dt);
                if k > 30 && k % every == 0 {
                    let reach = figure.compare(&actor, &solid, &model, t, &mut hits);
                    if a.trace {
                        out += &format!("    {t:5.2}");
                        for (part, [y, z]) in reach {
                            out += &format!("  {part} {:.2} {z:.2}", sill.y - y);
                        }
                        out += "\n";
                    }
                }
            }
            for ((what, node), h) in hits {
                let size = h.high - h.low;
                out += &format!(
                    "    {what:9} {node:20} {:4.1}..{:4.1} s, y {:.2}..{:.2}, z {:.2}..{:.2}, {:.2} wide\n",
                    h.first, h.last, h.low.y, h.high.y, h.low.z, h.high.z, size.x,
                );
            }
            out
        })
        .collect();
    print!("{}", lines.concat());
    println!("Opening and closing the door");
    let moving: Vec<Solid> = (1..20)
        .into_par_iter()
        .map(|i| Solid::new(&model, &state(i as f32 / 20.0), near))
        .collect();
    let door = &spec.luggage_doors[bay.door];
    let mut hits = Hits::new();
    for figure in &figures {
        for ground in [0.0, 0.15] {
            let mut actor = Actor::new(figure.character.clone(), 3);
            let mut stage = Stage::standing(Transform::default());
            stage.position = Vec3::new(sill.x, sill.y - CLEAR_OF_DOOR, ground);
            stage.facing = FRAC_PI_2;
            stage.activity = A::Stand;
            for (i, solid) in moving.iter().enumerate() {
                let (out, up) = LuggageBay::handle((i + 1) as f32 / 20.0);
                let x = sill.x + 0.25 * door.width;
                stage.task = Some(Task::Raise(Vec3::new(x, sill.y - out, up)));
                for _ in 0..12 {
                    actor.update(&stage, &|_| ground, 1.0 / 60.0);
                }
                figure.compare(&actor, solid, &model, i as f32, &mut hits);
            }
        }
    }
    // The hand on the handle belongs there.
    for ((what, node), h) in hits {
        println!("    {what:9} {node:20} {h:?}");
    }
    Ok(())
}

fn bag(kind: BagKind, size: [u16; 3]) -> Prop {
    Prop::Bag {
        kind,
        color: [120, 30, 40],
        size,
    }
}
