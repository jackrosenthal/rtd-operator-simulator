//! Curved bodies: a smooth solid from side views and widths, meshed, and cut
//! along outlines projected onto the surface.

use std::collections::HashMap;

use glam::{Vec2, Vec3};

use crate::patch::Curve;
use crate::region::{Contour, Region};

/// Points here are (distance behind the front bumper, left, up), on the left
/// half of a symmetric body.
pub type Point = Vec3;

/// Closed outline of a side view, as (distance behind the front, height).
#[derive(Clone, Debug)]
pub struct Outline(pub Contour);

impl Outline {
    /// Each corner is (s, z, distance from the corner where a curve starts).
    pub fn new(corners: &[(f32, f32, f32)]) -> Self {
        let n = corners.len();
        let at = |i: usize| Vec2::new(corners[i % n].0, corners[i % n].1);
        let mut out = Vec::new();
        for (i, &(_, _, t)) in corners.iter().enumerate() {
            let (a, p, b) = (at(i + n - 1), at(i), at(i + 1));
            let reach = |q: Vec2| t.min(p.distance(q) * 0.499);
            let (u, v) = (
                (a - p).normalize_or_zero() * reach(a),
                (b - p).normalize_or_zero() * reach(b),
            );
            if t < 0.004 {
                out.push(p);
                continue;
            }
            let bend = (-u).angle_to(v).abs();
            let steps = ((bend * 8.0) as usize).clamp(2, 10);
            for k in 0..=steps {
                let f = k as f32 / steps as f32;
                let (l, r) = (p + u * (1.0 - f), p + v * f);
                out.push(l.lerp(r, f));
            }
        }
        out.dedup_by(|a, b| a.distance(*b) < 1e-4);
        if crate::region::area(&out) < 0.0 {
            out.reverse();
        }
        Self(out)
    }

    /// Negative inside.
    fn distance(&self, p: Vec2) -> f32 {
        let c = &self.0;
        let mut best = f32::INFINITY;
        let mut inside = false;
        let mut a = c[c.len() - 1];
        for &b in c {
            let (e, w) = (b - a, p - a);
            let t = (w.dot(e) / e.length_squared()).clamp(0.0, 1.0);
            best = best.min((w - e * t).length_squared());
            if (a.y > p.y) != (b.y > p.y) && p.x < e.x * (p.y - a.y) / e.y + a.x {
                inside = !inside;
            }
            a = b;
        }
        let d = best.sqrt();
        if inside { -d } else { d }
    }

    /// The outline moved inward by `d`.
    pub fn inset(&self, d: f32) -> Region {
        let c = &self.0;
        let n = c.len();
        let points = (0..n).map(|i| {
            let (a, p, b) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            let (u, v) = ((p - a).normalize(), (b - p).normalize());
            let m = (u.perp() + v.perp()).normalize_or(u.perp());
            p + m * (d / m.dot(u.perp()).max(0.4))
        });
        Region::polygon(points)
    }
}

/// How an end narrows in plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct End {
    /// Distance from the end over which the sides draw in, and by how much.
    pub taper: [f32; 2],
    /// How far the end falls back between the center line and the side.
    pub bow: f32,
}

/// Bulge of the side around a wheel.
#[derive(Clone, Copy, Debug)]
pub struct Flare {
    pub center: Vec2,
    pub radius: f32,
    pub band: f32,
    pub out: f32,
}

/// Crease along the side, above which the surface steps in.
#[derive(Clone, Copy, Debug)]
pub struct Fold {
    /// Ends of the crease in the side view.
    pub line: [Vec2; 2],
    pub depth: f32,
    /// Height over which the surface steps in, and over which it returns.
    pub run: [f32; 2],
}

impl Fold {
    fn inset(&self, s: f32, z: f32) -> f32 {
        let [a, b] = self.line;
        let t = (s - a.x) / (b.x - a.x);
        let up = z - (a.y + (b.y - a.y) * t);
        if t <= 0.0 || t >= 1.0 || up <= 0.0 {
            return 0.0;
        }
        let [run, back] = self.run;
        self.depth
            * ramp(t.min(1.0 - t) / 0.12)
            * (up / run).min(1.0)
            * (1.0 - ramp((up - run) / back))
    }
}

/// Part of a body: a side view given a width.
#[derive(Clone, Debug)]
pub struct Mass {
    pub outline: Outline,
    pub half: f32,
    /// Inset of the side by height.
    pub side: Curve,
    pub front: End,
    pub rear: End,
    /// Drop of the top between the center line and the side.
    pub crown: f32,
    /// Radius of the edge between the side and the other faces.
    pub edge: f32,
    pub flares: Vec<Flare>,
    pub folds: Vec<Fold>,
    /// Height of a ledge across the rear, and how deep the ledge is.
    pub shelf: Option<[f32; 2]>,
}

fn ramp(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Mass {
    fn extent(&self) -> [Vec2; 2] {
        self.outline
            .0
            .iter()
            .fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[a, b], &p| {
                [a.min(p), b.max(p)]
            })
    }

    /// Half width at a point of the side view.
    pub fn width(&self, s: f32, z: f32, [a, b]: [f32; 2]) -> f32 {
        let draw = |e: &End, d: f32| {
            let t = ((e.taper[0] - d) / e.taper[0].max(1e-3)).clamp(0.0, 1.3);
            e.taper[1] * t.powf(2.3)
        };
        let mut w =
            self.half - self.side.at(z) - draw(&self.front, s - a) - draw(&self.rear, b - s);
        for f in &self.flares {
            let t = (Vec2::new(s, z).distance(f.center) - f.radius) / f.band;
            w += f.out * (1.0 - ramp(t));
        }
        for f in &self.folds {
            w -= f.inset(s, z);
        }
        w
    }

    fn distance(&self, p: Point, ends: [f32; 2], mid: f32) -> f32 {
        let q = (p.y / self.half).min(1.15);
        let q2 = q * q;
        let f = ((p.x - ends[0]) / (ends[1] - ends[0])).clamp(0.0, 1.0);
        let ledge = self.shelf.map_or(0.0, |[z, depth]| {
            depth * ((p.z - z) / 0.02 + 0.5).clamp(0.0, 1.0) * ramp((f - 0.7) / 0.2)
        });
        let s = p.x + ledge - self.front.bow * q2 * (1.0 - ramp(f / 0.5))
            + self.rear.bow * q2 * ramp((f - 0.5) / 0.5);
        let z = p.z + self.crown * q2 * ramp((p.z - mid) / 0.25);
        let a = self.outline.distance(Vec2::new(s, z));
        let b = p.y - self.width(p.x, p.z, ends);
        let r = self.edge;
        a.max(b).min(-r) + Vec2::new((a + r).max(0.0), (b + r).max(0.0)).length()
    }
}

/// Smooth union of masses.
#[derive(Clone, Debug)]
pub struct Solid {
    masses: Vec<(Mass, [f32; 2], f32)>,
    /// Size of the fillet where masses meet.
    blend: f32,
}

impl Solid {
    pub fn new(masses: Vec<Mass>, blend: f32) -> Self {
        let masses = masses
            .into_iter()
            .map(|m| {
                let [a, b] = m.extent();
                (m, [a.x, b.x], a.y + (b.y - a.y) * 0.5)
            })
            .collect();
        Self { masses, blend }
    }

    pub fn mass(&self, i: usize) -> (&Mass, [f32; 2]) {
        (&self.masses[i].0, self.masses[i].1)
    }

    pub fn distance(&self, p: Point) -> f32 {
        let p = Vec3::new(p.x, p.y.abs(), p.z);
        let k = self.blend;
        self.masses
            .iter()
            .map(|(m, ends, mid)| m.distance(p, *ends, *mid))
            .reduce(|a, b| {
                let h = (k - (a - b).abs()).max(0.0) / k;
                a.min(b) - h * h * k * 0.25
            })
            .unwrap_or(1.0)
    }

    fn gradient(&self, p: Point) -> Vec3 {
        const E: f32 = 0.002;
        [
            Vec3::new(1.0, -1.0, -1.0),
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(-1.0, 1.0, -1.0),
            Vec3::ONE,
        ]
        .iter()
        .map(|&d| d * self.distance(p + d * E))
        .sum::<Vec3>()
            / (4.0 * E)
    }

    pub fn normal(&self, p: Point) -> Vec3 {
        let mut n = self.gradient(p);
        if p.y == 0.0 {
            n.y = 0.0;
        }
        n.normalize_or(Vec3::Z)
    }

    /// The surface point near `p`.
    pub fn settle(&self, mut p: Point, steps: usize) -> Point {
        let center = p.y == 0.0;
        for _ in 0..steps {
            let g = self.gradient(p);
            let step = g * (self.distance(p) / g.length_squared().max(0.2));
            p -= step.clamp_length_max(0.03);
            if center {
                p.y = 0.0;
            }
        }
        p
    }

    /// Where a ray first meets the surface.
    pub fn hit(&self, from: Point, dir: Vec3) -> Option<Point> {
        let mut p = from;
        for _ in 0..400 {
            let d = self.distance(p);
            if d < 5e-4 {
                return Some(p);
            }
            p += dir * (d * 0.7).max(5e-4);
            if p.distance(from) > 14.0 {
                break;
            }
        }
        None
    }

    /// Meshes the left half, in squares of about `cell`.
    pub fn skin(&self, cell: f32) -> Skin<'_> {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for (m, ..) in &self.masses {
            let [a, b] = m.extent();
            let wide = m.half + m.flares.iter().map(|f| f.out).fold(0.0, f32::max);
            lo = lo.min(Vec3::new(a.x, 0.0, a.y));
            hi = hi.max(Vec3::new(b.x, wide, b.y));
        }
        lo -= Vec3::new(cell * 1.4, 0.0, cell * 1.4);
        let n = ((hi - lo) / cell).ceil().as_usizevec3() + glam::USizeVec3::splat(2);
        // Grid points sit half a cell off the center line, whose cells then
        // straddle the plane of symmetry.
        let point = |i: usize, j: usize, k: usize| {
            lo + Vec3::new(i as f32, j as f32 + 0.5, k as f32) * cell - Vec3::Y * lo.y
        };
        let index = |i: usize, j: usize, k: usize| (i * n.y + j) * n.z + k;
        let mut field = vec![0.0f32; n.x * n.y * n.z];
        for i in 0..n.x {
            for j in 0..n.y {
                let mut k = 0;
                while k < n.z {
                    let d = self.distance(point(i, j, k));
                    field[index(i, j, k)] = d;
                    // The field changes no faster than about 1.2 per meter.
                    let skip = ((d.abs() / (cell * 1.35)) as usize).saturating_sub(1);
                    for m in k + 1..(k + 1 + skip).min(n.z) {
                        field[index(i, j, m)] = d;
                    }
                    k += 1 + skip;
                }
            }
        }
        let at = |i: usize, j: isize, k: usize| field[index(i, j.max(0) as usize, k)];
        let mut skin = Skin {
            solid: self,
            points: Vec::new(),
            normals: Vec::new(),
            faces: Vec::new(),
        };
        let mut cells: HashMap<[usize; 3], u32> = HashMap::new();
        let mut corner = |skin: &mut Skin, c: [usize; 3]| {
            *cells.entry(c).or_insert_with(|| {
                let [i, j, k] = c;
                let grid = |a: usize, b: usize, d: usize| {
                    let y = j as isize - 1 + b as isize;
                    let mut p = point(i + a, 0, k + d);
                    p.y = (y as f32 + 0.5) * cell;
                    (p, at(i + a, y, k + d))
                };
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for e in 0..12 {
                    let (axis, u, v) = (e / 4, e & 1, e >> 1 & 1);
                    let pick = |t: usize| match axis {
                        0 => grid(t, u, v),
                        1 => grid(u, t, v),
                        _ => grid(u, v, t),
                    };
                    let ((p, a), (q, b)) = (pick(0), pick(1));
                    if (a < 0.0) != (b < 0.0) {
                        sum += p.lerp(q, a / (a - b));
                        count += 1.0;
                    }
                }
                let mut p = sum / f32::max(count, 1.0);
                if j == 0 {
                    p.y = 0.0;
                }
                let p = self.settle(p, 3);
                skin.push(p)
            })
        };
        for i in 1..n.x - 1 {
            for j in 0..n.y - 1 {
                for k in 1..n.z - 1 {
                    let here = at(i, j as isize, k) < 0.0;
                    let mut quad = |skin: &mut Skin, c: [[usize; 3]; 4]| {
                        let v = c.map(|c| corner(skin, c));
                        // The shorter diagonal keeps ridges straight.
                        let p = v.map(|v| skin.points[v as usize]);
                        let split = if p[0].distance_squared(p[2]) <= p[1].distance_squared(p[3]) {
                            [[v[0], v[1], v[2]], [v[0], v[2], v[3]]]
                        } else {
                            [[v[1], v[2], v[3]], [v[1], v[3], v[0]]]
                        };
                        for t in split {
                            skin.face(t, 0);
                        }
                    };
                    if here != (at(i + 1, j as isize, k) < 0.0) {
                        quad(
                            &mut skin,
                            [[i, j, k - 1], [i, j + 1, k - 1], [i, j + 1, k], [i, j, k]],
                        );
                    }
                    if here != (at(i, j as isize + 1, k) < 0.0) {
                        let j = j + 1;
                        quad(
                            &mut skin,
                            [[i - 1, j, k - 1], [i, j, k - 1], [i, j, k], [i - 1, j, k]],
                        );
                    }
                    if here != (at(i, j as isize, k + 1) < 0.0) {
                        quad(
                            &mut skin,
                            [[i - 1, j, k], [i, j, k], [i, j + 1, k], [i - 1, j + 1, k]],
                        );
                    }
                }
            }
        }
        skin
    }
}

/// Direction from which an outline is projected.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: Point,
    pub u: Vec3,
    pub v: Vec3,
    /// Direction to the viewer.
    pub toward: Vec3,
    /// Least cosine between the surface's normal and `toward`.
    pub facing: f32,
}

impl View {
    const fn new(u: Vec3, v: Vec3, toward: Vec3, facing: f32) -> Self {
        Self {
            origin: Vec3::ZERO,
            u,
            v,
            toward,
            facing,
        }
    }

    /// Outlines are (s, z).
    pub const SIDE: Self = Self::new(Vec3::X, Vec3::Z, Vec3::Y, 0.25);
    /// Side view that also reaches faces turned to the front and rear.
    pub const AROUND: Self = Self::new(Vec3::X, Vec3::Z, Vec3::Y, -2.0);
    /// Outlines are (y, z).
    pub const FRONT: Self = Self::new(Vec3::Y, Vec3::Z, Vec3::NEG_X, 0.2);
    pub const REAR: Self = Self::new(Vec3::Y, Vec3::Z, Vec3::X, 0.2);
    /// Outlines are (s, y).
    pub const TOP: Self = Self::new(Vec3::X, Vec3::Y, Vec3::Z, 0.25);

    /// Horizontal view of a front corner, `angle` from straight ahead.
    pub fn front_corner(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self::new(Vec3::new(s, c, 0.0), Vec3::Z, Vec3::new(-c, s, 0.0), 0.05)
    }

    /// Horizontal view of a rear corner, `angle` from straight behind.
    pub fn rear_corner(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self::new(Vec3::new(-s, c, 0.0), Vec3::Z, Vec3::new(c, s, 0.0), 0.05)
    }

    /// Square view of a leaning pane whose center line runs up from `a` to
    /// `b` in the side view.  Outlines are (y, distance from `a`).
    pub fn pane(a: Vec2, b: Vec2, front: bool) -> Self {
        let up = (b - a).normalize();
        let out = if front { up.perp() } else { -up.perp() };
        Self {
            origin: Vec3::new(a.x, 0.0, a.y),
            ..Self::new(
                Vec3::Y,
                Vec3::new(up.x, 0.0, up.y),
                Vec3::new(out.x, 0.0, out.y),
                0.3,
            )
        }
    }

    pub fn flat(&self, p: Point) -> Vec2 {
        let d = p - self.origin;
        Vec2::new(d.dot(self.u), d.dot(self.v))
    }
}

pub type Tag = u8;

/// Triangle mesh of half a body, in tagged pieces.
pub struct Skin<'a> {
    pub solid: &'a Solid,
    pub points: Vec<Point>,
    pub normals: Vec<Vec3>,
    pub faces: Vec<([u32; 3], Tag)>,
}

impl Skin<'_> {
    fn push(&mut self, p: Point) -> u32 {
        self.points.push(p);
        self.normals.push(self.solid.normal(p));
        self.points.len() as u32 - 1
    }

    /// Adds a triangle that faces outward.
    fn face(&mut self, t: [u32; 3], tag: Tag) {
        let [a, b, c] = t.map(|i| self.points[i as usize]);
        let g = (b - a).cross(c - a);
        if g.length_squared() < 1e-14 {
            return;
        }
        let n: Vec3 = t.iter().map(|&i| self.normals[i as usize]).sum();
        // (s, y, z) is left-handed, so this winds correctly once x = -s.
        let t = if g.dot(n) > 0.0 {
            [t[0], t[2], t[1]]
        } else {
            t
        };
        self.faces.push((t, tag));
    }

    /// Gives `tag` to the part of the faces tagged `over` that lies inside
    /// `region`, seen from `view`.
    pub fn cut(&mut self, view: &View, region: &Region, over: &[Tag], tag: Tag) {
        if region.is_empty() {
            return;
        }
        let (lo, hi) = region.bounds();
        let edges: Vec<(Vec2, Vec2)> = region
            .contours()
            .flat_map(|c| (0..c.len()).map(move |i| (c[i], c[(i + 1) % c.len()])))
            .collect();
        let toward = view.toward;
        let mut welds: HashMap<[i32; 3], u32> = HashMap::new();
        let key = |p: Point| (p * 8000.0).round().as_ivec3().to_array();
        let faces = std::mem::take(&mut self.faces);
        for (t, old) in faces {
            let corners = t.map(|i| self.points[i as usize]);
            let flat = corners.map(|p| view.flat(p));
            let (a, b) = (
                flat[0].min(flat[1]).min(flat[2]),
                flat[0].max(flat[1]).max(flat[2]),
            );
            let n: Vec3 = t.iter().map(|&i| self.normals[i as usize]).sum::<Vec3>() / 3.0;
            let skip = !over.contains(&old)
                || a.cmpgt(hi).any()
                || b.cmplt(lo).any()
                || n.dot(toward) < view.facing;
            let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
            if skip || area.abs() < 1e-9 {
                self.faces.push((t, old));
                continue;
            }
            let crossed = edges.iter().any(|&(p, q)| meets(&flat, p, q));
            if !crossed {
                let c = (flat[0] + flat[1] + flat[2]) / 3.0;
                let tag = if region.contains(c) { tag } else { old };
                self.faces.push((t, tag));
                continue;
            }
            for (i, p) in corners.iter().enumerate() {
                welds.entry(key(*p)).or_insert(t[i]);
            }
            let whole = Region::polygon(flat);
            for (part, tag) in [(whole.intersect(region), tag), (whole.minus(region), old)] {
                let (points, indices) = part.triangulate();
                let ids: Vec<u32> = points
                    .iter()
                    .map(|&q| {
                        let v = (q - flat[0]).perp_dot(flat[2] - flat[0]) / area;
                        let w = (flat[1] - flat[0]).perp_dot(q - flat[0]) / area;
                        let p = corners[0]
                            + (corners[1] - corners[0]) * v
                            + (corners[2] - corners[0]) * w;
                        // Look up before settling, since both sides of an
                        // edge interpolate the same chord.
                        if let Some(&i) = welds.get(&key(p)) {
                            return i;
                        }
                        let mut on = p;
                        if on.y.abs() < 1e-5 {
                            on.y = 0.0;
                        }
                        let i = self.push(self.solid.settle(on, 2));
                        welds.insert(key(p), i);
                        i
                    })
                    .collect();
                for t in indices.as_chunks::<3>().0 {
                    self.face(
                        [ids[t[0] as usize], ids[t[1] as usize], ids[t[2] as usize]],
                        tag,
                    );
                }
            }
        }
    }

    /// Retags whole faces.
    pub fn mark(&mut self, over: Tag, tag: Tag, f: impl Fn(Point, Vec3) -> bool) {
        for (t, old) in &mut self.faces {
            if *old == over {
                let c = t.iter().map(|&i| self.points[i as usize]).sum::<Vec3>() / 3.0;
                let n = t.iter().map(|&i| self.normals[i as usize]).sum::<Vec3>() / 3.0;
                if f(c, n) {
                    *old = tag;
                }
            }
        }
    }
}

/// Whether a segment touches a triangle.
fn meets(t: &[Vec2; 3], p: Vec2, q: Vec2) -> bool {
    let d = q - p;
    let side = t.map(|v| d.perp_dot(v - p));
    if side.iter().all(|&s| s > 0.0) || side.iter().all(|&s| s < 0.0) {
        return false;
    }
    let turn = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
    // Clips the segment against the triangle's edges.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let e = (b - a) * turn;
        let (at, by) = (e.perp_dot(p - a), e.perp_dot(d));
        if by.abs() < 1e-12 {
            if at < 0.0 {
                return false;
            }
        } else if by > 0.0 {
            lo = lo.max(-at / by);
        } else {
            hi = hi.min(-at / by);
        }
    }
    lo <= hi
}

/// Band of `width` along an open path.
pub fn strip(path: &[Vec2], width: f32) -> Region {
    let n = path.len();
    let side = |i: usize, k: f32| {
        let a = if i > 0 {
            path[i] - path[i - 1]
        } else {
            path[1] - path[0]
        };
        let b = if i + 1 < n { path[i + 1] - path[i] } else { a };
        let (a, b) = (a.normalize_or(Vec2::X), b.normalize_or(Vec2::X));
        let m = (a.perp() + b.perp()).normalize_or(a.perp());
        path[i] + m * (k * width * 0.5 / m.dot(a.perp()).max(0.5))
    };
    Region::polygon(
        (0..n)
            .map(|i| side(i, -1.0))
            .chain((0..n).rev().map(|i| side(i, 1.0))),
    )
}
