//! Light inside a vehicle, traced once per model: how much of the sky and of
//! the ceiling lamps reaches each vertex, past the roof, pillars, partitions,
//! and seats.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::time::Duration;

use glam::{Affine3A, Mat3, Vec2, Vec3, Vec3A, Vec4};
use obvhs::BvhBuildParams;
use obvhs::bvh2::{Bvh2, builder::build_bvh2_from_tris};
use obvhs::ray::{Ray, RayHit};
use obvhs::triangle::Triangle;
use rayon::prelude::*;
use rtd_render::{Image, MeshData, Pattern, Room, srgb};

use crate::model::{Beam, Cabin, Level, VehicleModel};
use crate::palette::Mat;

/// Longest edge of a surface near the operator, in meters.  Light varies
/// along a wall or a floor which the model draws with a few large triangles.
const EDGE: f32 = 0.22;

/// Brightness of the ground, as a share of the average surroundings.
const GROUND: f32 = 0.8;
/// The same below the vehicle.
const UNDER: f32 = 0.12;

/// Twice the area in square meters below which a triangle's light is a guess.
const SMALL: f32 = 0.004;

/// The same of a broad surface.
const BROAD: f32 = 0.01;

/// Rays from each vertex, by [`Rays`], and from each triangle that returns
/// light.
const RAYS: [usize; 3] = [40, 80, 256];
const COARSE: usize = 40;

/// Fills `MeshData::indoor` and `MeshData::occlusion` of surfaces indoors.
pub(crate) fn bake(m: &mut VehicleModel) {
    let rest: Vec<Affine3A> = (0..m.nodes.len()).map(|i| m.rest(i)).collect();
    let eye = m.eye;
    for (n, xf) in m
        .nodes
        .iter_mut()
        .zip(&rest)
        .filter(|(n, _)| !rolls(&n.name))
    {
        // Longer farther back.
        let most = |p: Vec3| {
            let away = xf.transform_point3(p).distance(eye);
            EDGE * (away / 2.5).clamp(1.0, 3.0)
        };
        for (level, mesh) in &mut n.meshes {
            if *level == Level::Cab {
                *mesh = refine(mesh, most);
            }
        }
    }
    let room = Solid::new(m, &rest);
    let mut points = Points::new(m.eye);
    let mut groups = Vec::new();
    let near = |l: Level| l <= Level::Near;
    for (n, &xf) in m.nodes.iter().zip(&rest) {
        for (level, mesh) in &n.meshes {
            if near(*level) && !rolls(&n.name) {
                groups.push(points.of(mesh, xf));
            }
        }
    }
    let light = room.light(&points.list);
    m.cabin = Some(room.panorama(m));
    let mut groups = groups.into_iter();
    for n in &mut m.nodes {
        for (level, mesh) in &mut n.meshes {
            if !near(*level) || rolls(&n.name) {
                continue;
            }
            let Some(group) = groups.next() else {
                continue;
            };
            let mut lit: Vec<[u8; 2]> = group
                .iter()
                .map(|&g| light.get(g as usize).copied().unwrap_or([255, 0]))
                .collect();
            brighten(mesh, &mut lit);
            keep_out(mesh, &mut lit);
            even(mesh, &mut lit);
            for (i, [sky, indoor]) in lit.into_iter().enumerate() {
                if indoor > 0 {
                    [mesh.occlusion[i], mesh.indoor[i]] = [sky, indoor];
                }
            }
        }
    }
}

/// Lifts points much darker than all around: a tube, a bracket, or a screw
/// which touches a panel at one vertex would leave a stain as wide as the
/// panel's triangles.
fn brighten(mesh: &MeshData, lit: &mut [[u8; 2]]) {
    const LEAST: f32 = 0.7;
    let mut edges: Vec<(u32, u32)> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .flat_map(|(a, b)| [(a, b), (b, a)])
        .filter(|&(a, b)| {
            let n = [a, b].map(|i| mesh.normals[i as usize]);
            n[0].dot(n[1]) > 0.8 && lit[b as usize][1] > 0
        })
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let mut around = Vec::new();
    for _ in 0..2 {
        let old = lit.to_vec();
        for near in edges.chunk_by(|a, b| a.0 == b.0).filter(|n| n.len() > 2) {
            let i = near[0].0 as usize;
            if old[i][1] == 0 {
                continue;
            }
            for k in 0..2 {
                around.clear();
                around.extend(near.iter().map(|e| old[e.1 as usize][k]));
                around.sort_unstable();
                let usual = f32::from(around[around.len() / 2]);
                lit[i][k] = old[i][k].max((usual * LEAST) as u8);
            }
        }
    }
}

/// Averages neighbors on curved surfaces, where a crease sees less past the
/// next facet than the middle of a facet does.
fn even(mesh: &MeshData, lit: &mut [[u8; 2]]) {
    let normal = |i: u32| mesh.normals[i as usize];
    let mut edges: Vec<(u32, u32)> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .flat_map(|(a, b)| [(a, b), (b, a)])
        .filter(|&(a, b)| normal(a).dot(normal(b)) > 0.8 && lit[b as usize][1] > 0)
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let curved: Vec<&[(u32, u32)]> = edges
        .chunk_by(|a, b| a.0 == b.0)
        .filter(|n| lit[n[0].0 as usize][1] > 0)
        .filter(|n| n.iter().any(|&(a, b)| normal(a).dot(normal(b)) < 0.9995))
        .collect();
    for _ in 0..2 {
        let old = lit.to_vec();
        for near in &curved {
            let i = near[0].0 as usize;
            for k in 0..2 {
                let sum: u32 = near.iter().map(|e| u32::from(old[e.1 as usize][k])).sum();
                let mean = sum / near.len() as u32;
                lit[i][k] = u8::midpoint(old[i][k], mean as u8).max(k as u8);
            }
        }
    }
}

/// Takes the light from every piece of paint with a corner outdoors, since
/// a panel's corners in a vent or a window frame would shade the panel.
fn keep_out(mesh: &MeshData, lit: &mut [[u8; 2]]) {
    let mut root: Vec<u32> = (0..lit.len() as u32).collect();
    fn find(root: &mut [u32], mut i: u32) -> u32 {
        while root[i as usize] != i {
            root[i as usize] = root[root[i as usize] as usize];
            i = root[i as usize];
        }
        i
    }
    let paint = mesh
        .sections
        .iter()
        .filter(|s| s.material.0 == Mat::Paint as u32)
        .flat_map(|s| s.indices.clone())
        .map(|i| mesh.indices[i as usize]);
    let corners: Vec<u32> = paint.collect();
    for t in corners.as_chunks::<3>().0 {
        for i in [t[1], t[2]] {
            let (a, b) = (find(&mut root, t[0]), find(&mut root, i));
            root[a as usize] = b;
        }
    }
    let mut out = vec![false; lit.len()];
    for &i in &corners {
        let r = find(&mut root, i) as usize;
        out[r] |= lit[i as usize][1] == 0;
    }
    for &i in &corners {
        if out[find(&mut root, i) as usize] {
            lit[i as usize] = [255, 0];
        }
    }
}

struct Point {
    at: Vec3,
    normal: Vec3,
    paint: bool,
    rays: Rays,
}

/// How finely to sample the light.
#[derive(Clone, Copy, PartialEq)]
enum Rays {
    /// Small parts.
    Few,
    /// Near the operator.
    More,
    /// Broad surfaces, where the eye catches uneven light.
    Most,
}

/// Rounded position and normal, and the rest of a [`Point`].
type Cell = ([i32; 3], [i8; 3], (bool, u8));

/// Places to light.  Vertices of small parts share one.
struct Points {
    eye: Vec3,
    list: Vec<Point>,
    seen: HashMap<Cell, u32>,
}

impl Points {
    fn new(eye: Vec3) -> Self {
        Self {
            eye,
            list: Vec::new(),
            seen: HashMap::new(),
        }
    }

    /// Index into `list` for each vertex, or `u32::MAX`.
    fn of(&mut self, mesh: &MeshData, xf: Affine3A) -> Vec<u32> {
        let turn = Mat3::from(xf.matrix3).inverse().transpose();
        let mut out = vec![u32::MAX; mesh.positions.len()];
        for s in &mesh.sections {
            let paint = s.material.0 == Mat::Paint as u32;
            if optics(s.material.0).is_some_and(|(pass, _)| pass > 0.0) {
                continue;
            }
            let part = &mesh.indices[s.indices.start as usize..s.indices.end as usize];
            for t in part.as_chunks::<3>().0 {
                let corners = t.map(|i| xf.transform_point3(mesh.positions[i as usize]));
                let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
                let area = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
                let broad = area.length_squared() > BROAD * BROAD;
                for (&i, p) in t.iter().zip(corners) {
                    let i = i as usize;
                    if out[i] != u32::MAX {
                        continue;
                    }
                    let normal = (turn * mesh.normals[i]).normalize_or(Vec3::Z);
                    let close = p.distance_squared(self.eye) < 1.5;
                    let (rays, cell, sides) = match close {
                        _ if broad => (Rays::Most, 0.03, 6.0),
                        true => (Rays::More, 0.03, 3.0),
                        false => (Rays::Few, 0.1, 1.6),
                    };
                    let key = (
                        (p / cell).round().as_ivec3().to_array(),
                        (normal * sides).round().as_i8vec3().to_array(),
                        (paint, rays as u8),
                    );
                    out[i] = *self.seen.entry(key).or_insert_with(|| {
                        // Off the seams, where walls meet.  Dials sink into
                        // bezels, which would shade the whole face.
                        let dial = s.material.0 == Mat::Dash as u32;
                        let far = if dial { 0.04 } else { 0.012 };
                        let into = (middle - p).clamp_length_max(far);
                        self.list.push(Point {
                            at: p + into,
                            normal,
                            paint,
                            rays,
                        });
                        self.list.len() as u32 - 1
                    });
                }
            }
        }
        out
    }
}

fn rolls(name: &str) -> bool {
    name.starts_with("wheel.") || name.starts_with("hub.")
}

/// Share of the light that passes, and the reflectance under a white tint.
fn optics(mat: u32) -> Option<(f32, f32)> {
    let is = |m: Mat| mat == m as u32;
    Some(match mat {
        _ if is(Mat::Lens) || is(Mat::Holes) || is(Mat::Scuffs) => return None,
        _ if is(Mat::Glass) => (0.45, 0.0),
        _ if is(Mat::Windshield) => (0.85, 0.0),
        _ if is(Mat::ShadeBand) => (0.3, 0.0),
        _ if is(Mat::Clear) => (0.88, 0.0),
        _ if is(Mat::Fabric) => (0.0, 0.08),
        _ if is(Mat::Dash) || is(Mat::Slot) => (0.0, 0.05),
        _ if is(Mat::Floor) || is(Mat::Panel) => (0.0, 0.55),
        _ if is(Mat::Sign) => (0.0, 0.4),
        _ if is(Mat::Paint) => (0.0, 0.5),
        _ if is(Mat::Steel) || is(Mat::Alloy) => (0.0, 0.5),
        _ => (0.0, 1.0),
    })
}

struct Surface {
    /// Share of the light that passes; 0 for solid surfaces.
    pass: f32,
    /// Light which the front returns: the sky's, as a share of the average
    /// surroundings, and the lamps', in lux.
    returned: [f32; 2],
    color: Vec3,
    /// Shines while the cabin lights are on.
    lamp: bool,
}

/// The solid and glass surfaces of a vehicle at rest.
struct Solid {
    triangles: Vec<Triangle>,
    surfaces: Vec<Surface>,
    bvh: Bvh2,
    lamps: Vec<Lamp>,
    /// Behind the front bumper, and to the side.
    size: Vec2,
}

struct Lamp {
    position: Vec3,
    intensity: f32,
    range: f32,
    cone: [f32; 2],
}

impl Lamp {
    fn new(b: &Beam, xf: Affine3A) -> Self {
        Self {
            position: xf.transform_point3(b.position),
            intensity: b.intensity,
            range: b.range,
            cone: b.cone.map(f32::cos),
        }
    }

    /// Illuminance without obstacles, as `incoming` in `lighting.wgsl` has it.
    fn lux(&self, p: Vec3, n: Vec3) -> f32 {
        let d = self.position - p;
        let r2 = d.length_squared().max(0.01);
        let dir = d / r2.sqrt();
        let window = (1.0 - (r2 / (self.range * self.range)).powi(2)).max(0.0);
        let [inner, outer] = self.cone;
        let t = ((dir.z - outer) / (inner - outer)).clamp(0.0, 1.0);
        let cone = t * t * (3.0 - 2.0 * t);
        self.intensity * window * window / r2 * cone * n.dot(dir).max(0.0)
    }
}

/// Light at a point.
struct Seen {
    /// Share of the surroundings in view, without what surfaces return.
    direct: f32,
    /// The same, with what surfaces return.
    sky: f32,
    /// Lux of the lamps, without obstacles, and as things are.
    open: f32,
    lamps: f32,
}

impl Solid {
    fn new(m: &VehicleModel, rest: &[Affine3A]) -> Self {
        let mut triangles = Vec::new();
        let mut surfaces = Vec::new();
        let mut albedo = Vec::new();
        for (n, &xf) in m.nodes.iter().zip(rest) {
            // The near level has every large part, with fewer triangles.
            // Coarser levels alone are stand-ins for distant views.
            let mesh = n
                .meshes
                .iter()
                .find(|(l, _)| *l == Level::Near)
                .or(n.meshes.first())
                .filter(|(l, _)| *l <= Level::Near);
            let Some((_, mesh)) = mesh else { continue };
            let mesh = refine(mesh, |_| 2.0 * EDGE);
            let points: Vec<Vec3A> = mesh
                .positions
                .iter()
                .map(|&p| xf.transform_point3(p).into())
                .collect();
            for s in &mesh.sections {
                let Some((pass, white)) = optics(s.material.0) else {
                    continue;
                };
                let part = &mesh.indices[s.indices.start as usize..s.indices.end as usize];
                for t in part.as_chunks::<3>().0 {
                    let [a, b, c] = t.map(|i| points[i as usize]);
                    if (b - a).cross(c - a).length_squared() < 1e-14 {
                        continue;
                    }
                    let [r, g, b2, _] = mesh.colors[t[0] as usize].map(u32::from);
                    let [r, g, b2] = srgb(r << 16 | g << 8 | b2);
                    triangles.push(Triangle {
                        v0: a,
                        v1: b,
                        v2: c,
                    });
                    surfaces.push(Surface {
                        pass,
                        returned: [0.0; 2],
                        color: Vec3::new(r, g, b2) * white,
                        lamp: n.name == "lamp.interior",
                    });
                    albedo.push(white * (0.2126 * r + 0.7152 * g + 0.0722 * b2));
                }
            }
        }
        let bvh = build_bvh2_from_tris(
            &triangles,
            BvhBuildParams::medium_build(),
            &mut Duration::default(),
        );
        let size = m.bounds();
        let mut room = Self {
            triangles,
            surfaces,
            bvh,
            lamps: m
                .beams
                .iter()
                .filter(|b| b.pattern == Pattern::Indoor && !b.shadows)
                .map(|b| Lamp::new(b, rest[b.node]))
                .collect(),
            size: Vec2::new(-size.min.x, size.max.y),
        };
        let rays = hemisphere(COARSE);
        for _ in 0..2 {
            let returned: Vec<[f32; 2]> = room
                .triangles
                .par_iter()
                .zip(&room.surfaces)
                .zip(&albedo)
                .map(|((t, s), &albedo)| {
                    if s.pass > 0.0 {
                        return [0.0; 2];
                    }
                    let n = Vec3::from((t.v1 - t.v0).cross(t.v2 - t.v0));
                    // Small parts return little light.
                    if n.length_squared() < SMALL * SMALL {
                        return [0.15 * albedo, 0.0];
                    }
                    let n = n.normalize_or(Vec3::Z);
                    let seen = room.seen(Vec3::from((t.v0 + t.v1 + t.v2) / 3.0), n, &rays);
                    [seen.sky * albedo, seen.lamps * albedo]
                })
                .collect();
            for (s, returned) in room.surfaces.iter_mut().zip(returned) {
                s.returned = returned;
            }
        }
        room
    }

    /// Follows a ray through glass: the light left, and the solid surface
    /// which the ray reaches from the front within `reach`.  Backs count as
    /// surfaces that return no light.
    fn trace(&self, mut p: Vec3A, d: Vec3A, mut reach: f32) -> (f32, Option<Option<usize>>) {
        let mut left = 1.0;
        for _ in 0..8 {
            let ray = Ray::new(p, d, 0.0, reach);
            let mut hit = RayHit::none();
            let id = |i: usize| self.bvh.primitive_indices[i] as usize;
            self.bvh
                .ray_traverse(ray, &mut hit, |ray, i| self.triangles[id(i)].intersect(ray));
            if hit.t >= reach {
                return (left, None);
            }
            let i = id(hit.primitive_id as usize);
            let t = &self.triangles[i];
            if self.surfaces[i].pass == 0.0 {
                let front = (t.v1 - t.v0).cross(t.v2 - t.v0).dot(d) < 0.0;
                return (left, Some(front.then_some(i)));
            }
            left *= self.surfaces[i].pass;
            p += d * (hit.t + 0.002);
            reach -= hit.t + 0.002;
        }
        (left, None)
    }

    /// Lifts a point of a detailed curve, such as a cushion, out of the same
    /// curve with fewer triangles.
    fn surface(&self, p: Vec3, n: Vec3) -> Vec3 {
        const MOST: f32 = 0.04;
        let ray = Ray::new((p + n * MOST).into(), (-n).into(), 0.0, MOST);
        let mut hit = RayHit::none();
        self.bvh.ray_traverse(ray, &mut hit, |ray, i| {
            self.triangles[self.bvh.primitive_indices[i] as usize].intersect(ray)
        });
        if hit.t >= MOST {
            return p;
        }
        let t = &self.triangles[self.bvh.primitive_indices[hit.primitive_id as usize] as usize];
        let facing = Vec3::from((t.v1 - t.v0).cross(t.v2 - t.v0)).normalize_or_zero();
        if facing.dot(n) > 0.7 {
            p + n * (MOST - hit.t)
        } else {
            p
        }
    }

    fn seen(&self, p: Vec3, n: Vec3, rays: &[Vec3]) -> Seen {
        let o = Vec3A::from(self.surface(p, n) + n * 0.006);
        let turn = basis(n);
        let mut out = Seen {
            direct: 0.0,
            sky: 0.0,
            open: 0.0,
            lamps: 0.0,
        };
        let weight = 1.0 / rays.len() as f32;
        for &r in rays {
            let d = Vec3A::from(turn * r);
            match self.trace(o, d, 60.0) {
                (left, None) => {
                    let seen = left * self.surroundings(o.into(), d.into()) * weight;
                    out.direct += seen;
                    out.sky += seen;
                }
                (left, Some(Some(i))) => {
                    let [sky, lamps] = self.surfaces[i].returned;
                    out.sky += left * sky * weight;
                    out.lamps += left * lamps * weight;
                }
                _ => {}
            }
        }
        for l in &self.lamps {
            let lux = l.lux(p, n);
            if lux <= 0.0 {
                continue;
            }
            out.open += lux;
            // The fixtures are long strips.
            for k in 0..4 {
                let to = l.position + Vec3::new(0.3 * (k as f32 - 1.5), 0.0, -0.04);
                let d = Vec3A::from(to) - o;
                let reach = d.length();
                if let (left, None) = self.trace(o, d / reach, reach - 0.02) {
                    out.lamps += lux * left * 0.25;
                }
            }
        }
        out
    }

    fn surroundings(&self, p: Vec3, d: Vec3) -> f32 {
        if d.z >= -0.001 {
            return 1.0;
        }
        let g = p - d * (p.z / d.z);
        let below = g.y.abs() < self.size.y + 0.3 && g.x < 0.6 && g.x > -self.size.x - 0.6;
        if below { UNDER } else { GROUND }
    }

    /// The cabin as the glass around the operator reflects it.
    fn panorama(&self, m: &VehicleModel) -> Cabin {
        const SIZE: [u32; 2] = [512, 256];
        let center = Vec3::new(m.eye.x + 0.45, 0.0, m.eye.z);
        // The nearest wall behind, such as a bulkhead, stands for the back.
        let mut far: Vec<f32> = hemisphere(COARSE)
            .iter()
            .map(|r| {
                let d = Vec3::new(-2.0 - r.z, r.x, r.y * 0.5).normalize();
                self.reach(center, d).0
            })
            .collect();
        far.sort_by(f32::total_cmp);
        let [up, down] = [Vec3::Z, Vec3::NEG_Z].map(|d| self.reach(center, d).0);
        let texel = |i: u32| {
            let u = ((i % SIZE[0]) as f32 + 0.5) / SIZE[0] as f32;
            let v = ((i / SIZE[0]) as f32 + 0.5) / SIZE[1] as f32;
            let (a, z) = ((0.5 - u) * TAU, (v * PI).cos());
            let d = (Vec2::from_angle(a) * (1.0 - z * z).sqrt()).extend(z);
            let window = match self.trace(center.into(), d.into(), 60.0) {
                (left, None) => left,
                _ => 0.0,
            };
            (self.nits(center, d) / Cabin::WHITE).extend(window)
        };
        let nits: Vec<Vec4> = (0..SIZE[0] * SIZE[1]).into_par_iter().map(texel).collect();
        // Soften the edges, which one ray for each pixel leaves jagged.
        let smooth = |i: u32| {
            let (x, y) = (i % SIZE[0], i / SIZE[0]);
            let mut sum = Vec4::ZERO;
            for (j, row) in [1.0, 4.0, 6.0, 4.0, 1.0].into_iter().enumerate() {
                for (k, column) in [1.0, 4.0, 6.0, 4.0, 1.0].into_iter().enumerate() {
                    let x = (x + SIZE[0] + k as u32 - 2) % SIZE[0];
                    let y = (y + j as u32).clamp(2, SIZE[1] + 1) - 2;
                    sum += nits[(y * SIZE[0] + x) as usize] * row * column / 256.0;
                }
            }
            let [r, g, b] = sum.truncate().to_array().map(|c| {
                let c = c.clamp(0.0, 1.0).sqrt();
                let c = if c <= 0.003_130_8 {
                    c * 12.92
                } else {
                    1.055 * c.powf(1.0 / 2.4) - 0.055
                };
                (c * 255.0).round() as u8
            });
            [r, g, b, (sum.w * 255.0).round() as u8]
        };
        let rgba: Vec<[u8; 4]> = (0..SIZE[0] * SIZE[1]).into_par_iter().map(smooth).collect();
        Cabin {
            image: Image {
                width: SIZE[0],
                height: SIZE[1],
                rgba: rgba.into_flattened(),
            },
            room: Room {
                center,
                back: center.x - far[far.len() / 2],
                half_width: self.size.y - 0.1,
                floor: center.z - down,
                ceiling: center.z + up,
            },
        }
    }

    /// Distance to the first solid surface, and the surface.
    fn reach(&self, p: Vec3, d: Vec3) -> (f32, Option<usize>) {
        let (mut p, d) = (Vec3A::from(p), Vec3A::from(d));
        let start = p;
        for _ in 0..8 {
            let ray = Ray::new(p, d, 0.0, 60.0);
            let mut hit = RayHit::none();
            let id = |i: usize| self.bvh.primitive_indices[i] as usize;
            self.bvh
                .ray_traverse(ray, &mut hit, |ray, i| self.triangles[id(i)].intersect(ray));
            if hit.t >= 60.0 {
                break;
            }
            let i = id(hit.primitive_id as usize);
            p += d * hit.t;
            if self.surfaces[i].pass == 0.0 {
                return (p.distance(start), Some(i));
            }
            p += d * 0.002;
        }
        (60.0, None)
    }

    fn nits(&self, p: Vec3, d: Vec3) -> Vec3 {
        let (reach, Some(i)) = self.reach(p, d) else {
            return Vec3::ZERO;
        };
        let (s, t) = (&self.surfaces[i], &self.triangles[i]);
        let n = Vec3::from((t.v1 - t.v0).cross(t.v2 - t.v0)).normalize_or(Vec3::Z);
        let n = if n.dot(d) > 0.0 { -n } else { n };
        if s.lamp {
            // Diffusers throw most of the light straight out.
            return Vec3::splat(Cabin::WHITE) * n.dot(-d);
        }
        let seen = self.seen(p + d * reach, n, &[]);
        // Some light always comes from other walls.
        s.color * (seen.lamps + 0.12 * seen.open + 1.5) / PI
    }

    /// `MeshData::occlusion` and `MeshData::indoor` at each point.
    fn light(&self, points: &[Point]) -> Vec<[u8; 2]> {
        let sets = RAYS.map(hemisphere);
        points
            .par_iter()
            .map(|p| {
                let seen = self.seen(p.at, p.normal, &sets[p.rays as usize]);
                // The outside of the body keeps the renderer's own shade.
                if seen.direct > if p.paint { 0.3 } else { 0.6 } {
                    return [255, 0];
                }
                let share = if seen.open > 0.01 {
                    (seen.lamps / seen.open).min(2.0)
                } else {
                    1.0
                };
                [
                    (seen.sky.min(1.0) * 255.0).round() as u8,
                    1 + (share * 63.0).round() as u8,
                ]
            })
            .collect()
    }
}

/// Directions around z, crowded toward the pole as a matte surface weighs
/// light.
fn hemisphere(n: usize) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let r = ((i as f32 + 0.5) / n as f32).sqrt();
            let a = i as f32 * 2.399_963;
            Vec3::new(r * a.cos(), r * a.sin(), (1.0 - r * r).sqrt())
        })
        .collect()
}

fn basis(n: Vec3) -> Mat3 {
    let (u, v) = n.any_orthonormal_pair();
    Mat3::from_cols(u, v, n)
}

/// Splits triangles until no edge is longer than `most` at its middle.
fn refine(m: &MeshData, most: impl Fn(Vec3) -> f32) -> MeshData {
    let mut out = m.clone();
    let paint = Mat::Paint as u32;
    if m.sections.iter().all(|s| s.material.0 == paint) {
        return out;
    }
    out.indices.clear();
    out.sections.clear();
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    for s in &m.sections {
        let mut stack: Vec<[u32; 3]> = m.indices[s.indices.start as usize..s.indices.end as usize]
            .as_chunks::<3>()
            .0
            .to_vec();
        if s.material.0 == paint || optics(s.material.0).is_some_and(|(pass, _)| pass > 0.0) {
            out.triangles(s.material, stack.as_flattened());
            continue;
        }
        let mut done: Vec<[u32; 3]> = Vec::new();
        while let Some(t) = stack.pop() {
            let corners = t.map(|i| out.positions[i as usize]);
            // Lengths, and the same as shares of the limit.
            let edges: [[f32; 2]; 3] = std::array::from_fn(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 3]);
                let long = a.distance(b);
                [long, long / most((a + b) * 0.5)]
            });
            let k = (0..3)
                .max_by(|&a, &b| edges[a][1].total_cmp(&edges[b][1]))
                .unwrap_or(0);
            // Halves of a thin strip would look the same, except of a long
            // post, whose ends may lie inside other parts, in the dark.
            let [p, q, r] = corners;
            let across = (q - p).cross(r - p).length() / edges[k][0].max(1e-4);
            let limit = if across < 0.05 { 2.6 } else { 1.0 };
            if edges[k][1] <= limit {
                done.push(t);
                continue;
            }
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            let mid = *middles
                .entry((a.min(b), a.max(b)))
                .or_insert_with(|| middle(&mut out, a as usize, b as usize));
            stack.push([a, mid, c]);
            stack.push([mid, b, c]);
        }
        out.triangles(s.material, done.as_flattened());
    }
    out
}

fn middle(m: &mut MeshData, a: usize, b: usize) -> u32 {
    let i = m.vertex(
        (m.positions[a] + m.positions[b]) * 0.5,
        (m.normals[a] + m.normals[b]).normalize_or(m.normals[a]),
        (m.uvs[a] + m.uvs[b]) * 0.5,
    );
    m.colors[i as usize] = std::array::from_fn(|k| u8::midpoint(m.colors[a][k], m.colors[b][k]));
    m.occlusion[i as usize] = u8::midpoint(m.occlusion[a], m.occlusion[b]);
    i
}
