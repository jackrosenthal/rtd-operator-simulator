//! Moldings, coursed walls, and openings.

use super::skins::{COURSE, FIRST};
use std::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::kit::{Builder, Frame, Skin, polygon, shade, triangulate};

/// Offset of each corner of a plan path per meter outward.  Outward is to the
/// right of travel.
fn miters(path: &[Vec2]) -> Vec<Vec2> {
    let side = |a: Vec2, b: Vec2| -(b - a).normalize_or(Vec2::X).perp();
    (0..path.len())
        .map(|i| {
            let before = (i > 0).then(|| side(path[i - 1], path[i]));
            let after = (i + 1 < path.len()).then(|| side(path[i], path[i + 1]));
            match (before, after) {
                (Some(a), Some(b)) => (a + b) / (1.0 + a.dot(b)).max(0.2),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => Vec2::ZERO,
            }
        })
        .collect()
}

/// Plan points on a frame, from `(u, d)`.
pub fn trace(f: &Frame, points: &[(f32, f32)]) -> Vec<Vec2> {
    points
        .iter()
        .map(|&(u, d)| f.at(u, 0.0, d).truncate())
        .collect()
}

/// Light that reaches each point of a `(out, up)` profile past the parts that
/// stand farther out.  Shadow maps are too coarse for moldings.
fn openness(profile: &[(f32, f32)]) -> Vec<f32> {
    let hidden = |&(o, z): &(f32, f32)| {
        let over = |&(p, y): &(f32, f32)| {
            let (dx, dz) = (p - o, (y - z).abs());
            // What hangs above hides more than what stands below.
            let weight = if y >= z { 1.0 } else { 0.55 };
            weight * dx.max(0.0) / (dx.abs() + dz * 0.8 + 0.012)
        };
        profile.iter().map(over).fold(0.0, f32::max)
    };
    profile.iter().map(|p| 1.0 - 0.62 * hidden(p)).collect()
}

/// Sweeps a profile of `(out, up)` points along a plan path.  The path runs
/// left to right for a viewer outside, and the profile runs from the bottom up.
pub fn sweep(b: &mut Builder, s: impl Into<Skin>, path: &[Vec2], profile: &[(f32, f32)]) {
    let s = s.into();
    let m = miters(path);
    let light = openness(profile);
    let mut along = 0.0;
    for i in 0..path.len().saturating_sub(1) {
        let length = path[i].distance(path[i + 1]);
        let tangent = (path[i + 1] - path[i]).normalize_or(Vec2::X).extend(0.0);
        for (k, w) in profile.windows(2).enumerate() {
            let ((o0, z0), (o1, z1)) = (w[0], w[1]);
            let at = |k: usize, o: f32, z: f32| (path[k] + m[k] * o).extend(z);
            let q = [
                at(i, o0, z0),
                at(i + 1, o0, z0),
                at(i + 1, o1, z1),
                at(i, o1, z1),
            ];
            let v0 = z0 + o0;
            let v1 = if o0 == o1 {
                z1 + o0
            } else {
                v0 + Vec2::new(o1 - o0, z1 - z0).length()
            };
            let normal = (q[2] - q[0]).cross(q[3] - q[1]).normalize_or(Vec3::Z);
            // Undersides see only what the ground reflects.
            let turn = if normal.z < -0.5 { 0.8 } else { 1.0 };
            let c = [light[k], light[k + 1]].map(|l| shade(s.color, l * turn));
            let i = [
                (q[0], Vec2::new(along, v0), c[0]),
                (q[1], Vec2::new(along + length, v0), c[0]),
                (q[2], Vec2::new(along + length, v1), c[1]),
                (q[3], Vec2::new(along, v1), c[1]),
            ]
            .map(|(p, uv, c)| b.vertex(p, normal, tangent.extend(1.0), uv, c));
            b.indices(s.mat, &[i[0], i[1], i[2], i[0], i[2], i[3]]);
        }
        along += length;
    }
}

/// Courses with deep grooves between them, from `z0` to `z1`.  The material
/// has painted grooves, which geometry deepens when `cut`.
pub fn courses(b: &mut Builder, s: Skin, path: &[Vec2], [z0, z1]: [f32; 2], cut: bool) {
    const GROOVE: f32 = 0.05;
    const DEPTH: f32 = 0.055;
    let mut profile = vec![(0.0, z0)];
    let mut z = FIRST + ((z0 - FIRST) / COURSE).ceil() * COURSE;
    while cut && z < z1 {
        if z > z0 + 0.02 {
            profile.extend([
                (0.0, z - GROOVE),
                (-DEPTH, z - GROOVE),
                (-DEPTH, z),
                (0.0, z),
            ]);
        }
        z += COURSE;
    }
    profile.push((0.0, z1));
    sweep(b, s, path, &profile);
}

/// Calls `place` with a frame at even steps along the straight parts of a
/// path, starting and ending half a step from each corner.
pub fn along(path: &[Vec2], z: f32, step: f32, mut place: impl FnMut(&Frame, f32)) {
    for w in path.windows(2) {
        let f = Frame::wall(w[0].extend(z), w[1].extend(z));
        let length = w[0].distance(w[1]);
        let n = (length / step).round() as i32;
        for i in 0..n {
            let u = (i as f32 + 0.5) * length / n as f32;
            place(&f.moved(u, 0.0, 0.0), length / n as f32);
        }
    }
}

/// Flat shape on a frame, `d` meters out, with `(u, v)` as coordinates.
pub fn flat(b: &mut Builder, s: impl Into<Skin>, f: &Frame, outer: &[Vec2], d: f32) {
    flat_holed(b, s, f, outer, &[], d);
}

pub fn flat_holed(
    b: &mut Builder,
    s: impl Into<Skin>,
    f: &Frame,
    outer: &[Vec2],
    holes: &[Vec<Vec2>],
    d: f32,
) {
    let s = s.into();
    let mut poly = polygon(outer);
    poly.holes = holes
        .iter()
        .map(|h| h.iter().map(|p| p.to_array()).collect())
        .collect();
    let (points, idx) = triangulate(&poly);
    let i: Vec<u32> = points
        .iter()
        .map(|p| b.vertex(f.at(p.x, p.y, d), f.n, f.r.extend(1.0), *p, s.color))
        .collect();
    let idx: Vec<u32> = idx.iter().map(|&k| i[k as usize]).collect();
    b.indices(s.mat, &idx);
}

/// Smooth surface from a grid of points: `at(i, j)` with `i` to the right and
/// `j` up, seen from the front.  `tone` darkens the hollows.
pub fn sheet(
    b: &mut Builder,
    s: impl Into<Skin>,
    [n, m]: [usize; 2],
    at: impl Fn(f32, f32) -> Vec3,
    tone: impl Fn(f32, f32) -> f32,
    uv: impl Fn(f32, f32) -> Vec2,
) {
    let s = s.into();
    let mut first = None;
    for j in 0..=m {
        for i in 0..=n {
            let (x, y) = (i as f32, j as f32);
            let e = 0.35;
            let (du, dv) = (
                at((x + e).min(n as f32), y) - at((x - e).max(0.0), y),
                at(x, (y + e).min(m as f32)) - at(x, (y - e).max(0.0)),
            );
            let normal = du.cross(dv).normalize_or(Vec3::Z);
            let tangent = du.normalize_or(Vec3::X).extend(1.0);
            let k = b.vertex(
                at(x, y),
                normal,
                tangent,
                uv(x, y),
                shade(s.color, tone(x, y)),
            );
            first.get_or_insert(k);
        }
    }
    let base = first.unwrap_or(0);
    let row = n as u32 + 1;
    let mut idx = Vec::with_capacity(n * m * 6);
    for j in 0..m as u32 {
        for i in 0..n as u32 {
            let q = base + j * row + i;
            idx.extend([q, q + 1, q + row + 1, q, q + row + 1, q + row]);
        }
    }
    b.indices(s.mat, &idx);
}

/// Outline of a round-headed opening, from the left foot over the top to the
/// right foot.
#[derive(Clone, Copy)]
pub struct Hoop {
    pub u: f32,
    pub sill: f32,
    pub spring: f32,
    /// Radius along which [`Hoop::length`] counts.
    pub radius: f32,
}

impl Hoop {
    fn jamb(&self) -> f32 {
        self.spring - self.sill
    }

    pub fn length(&self) -> f32 {
        2.0 * self.jamb() + PI * self.radius
    }

    /// Point `r` meters from the axis, `s` meters along, and the direction
    /// away from the opening.
    pub fn at(&self, s: f32, r: f32) -> (Vec2, Vec2) {
        let j = self.jamb();
        let arc = PI * self.radius;
        if s <= j {
            (Vec2::new(self.u - r, self.sill + s), Vec2::NEG_X)
        } else if s < j + arc {
            let a = PI - (s - j) / self.radius;
            let d = Vec2::from_angle(a);
            (Vec2::new(self.u, self.spring) + d * r, d)
        } else {
            (Vec2::new(self.u + r, self.spring - (s - j - arc)), Vec2::X)
        }
    }

    /// Distances along with `n` steps around the arch and one per jamb.
    pub fn stops(&self, n: usize) -> Vec<f32> {
        let j = self.jamb();
        let mut out = vec![0.0];
        out.extend((0..=n).map(|i| j + PI * self.radius * i as f32 / n as f32));
        out.push(self.length());
        out.dedup();
        out
    }

    /// Closed outline at radius `r`, counterclockwise.
    pub fn outline(&self, r: f32, n: usize) -> Vec<Vec2> {
        self.stops(n)
            .iter()
            .rev()
            .map(|&s| self.at(s, r).0)
            .collect()
    }

    /// Sweeps a profile of `(radius, depth)` points, from the opening outward.
    pub fn sweep(
        &self,
        b: &mut Builder,
        s: impl Into<Skin>,
        f: &Frame,
        profile: &[(f32, f32)],
        n: usize,
    ) {
        let s = s.into();
        let stops = self.stops(n);
        for w in profile.windows(2) {
            let ((r0, d0), (r1, d1)) = (w[0], w[1]);
            let e = Vec2::new(r1 - r0, d1 - d0).normalize_or(Vec2::X);
            let mut last: Option<[u32; 2]> = None;
            for &t in &stops {
                let mut put = |r: f32, d: f32| {
                    let (p, out) = self.at(t, r);
                    let flat = f.r * out.x + f.up * out.y;
                    let normal = f.n * e.x - flat * e.y;
                    let tangent = f.up * out.x - f.r * out.y;
                    b.vertex(
                        f.at(p.x, p.y, d),
                        normal,
                        (-tangent).extend(1.0),
                        Vec2::new(t, r + d),
                        s.color,
                    )
                };
                let now = [put(r0, d0), put(r1, d1)];
                if let Some([a, z]) = last {
                    b.indices(s.mat, &[a, now[0], now[1], a, now[1], z]);
                }
                last = Some(now);
            }
        }
    }
}

/// Outline of an opening with a shallow arch: half width, sill, spring, and
/// rise.  Counterclockwise from the lower left.
pub fn segmental(u: f32, half: f32, sill: f32, spring: f32, rise: f32, n: usize) -> Vec<Vec2> {
    let mut out = vec![Vec2::new(u - half, sill), Vec2::new(u + half, sill)];
    if rise < 0.01 {
        out.extend([Vec2::new(u + half, spring), Vec2::new(u - half, spring)]);
        return out;
    }
    let r = (half * half + rise * rise) / (2.0 * rise);
    let a = (half / r).asin();
    out.extend((0..=n).map(|i| {
        let t = a - 2.0 * a * i as f32 / n as f32;
        Vec2::new(u + r * t.sin(), spring + rise - r + r * t.cos())
    }));
    out
}

/// Walls of an opening, from depth `d1` back to `d0`, facing into the opening.
pub fn reveal(b: &mut Builder, s: impl Into<Skin>, f: &Frame, ring: &[Vec2], [d0, d1]: [f32; 2]) {
    let s = s.into();
    let mut u = 0.0;
    for i in 0..ring.len() {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = p.distance(q);
        let v = |a: Vec2, d: f32| f.at(a.x, a.y, d);
        b.quad_uv(
            s,
            [v(p, d1), v(q, d1), v(q, d0), v(p, d0)],
            [
                Vec2::new(u, 0.0),
                Vec2::new(u + w, 0.0),
                Vec2::new(u + w, d1 - d0),
                Vec2::new(u, d1 - d0),
            ],
        );
        u += w;
    }
}

/// Solid with a flat front and back, between two depths.
pub fn solid(b: &mut Builder, s: impl Into<Skin>, f: &Frame, ring: &[Vec2], [d0, d1]: [f32; 2]) {
    let s = s.into();
    flat(b, s, f, ring, d1);
    let back: Vec<Vec2> = ring.iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect();
    flat(b, s, &f.flipped(), &back, -d0);
    edge(b, s, f, ring, [d0, d1]);
}

/// Sides of a solid, facing away from the ring.
pub fn edge(b: &mut Builder, s: impl Into<Skin>, f: &Frame, ring: &[Vec2], d: [f32; 2]) {
    let turned: Vec<Vec2> = ring.iter().rev().copied().collect();
    reveal(b, s, f, &turned, d);
}

/// Smooth curve through points, with `n` steps between neighbors.
pub fn curve(points: &[Vec2], n: usize) -> Vec<Vec2> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = Vec::new();
    for i in 0..points.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        out.extend((0..n).map(|k| {
            let t = k as f32 / n as f32;
            0.5 * (2.0 * b
                + (c - a) * t
                + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                + (3.0 * b - a - 3.0 * c + d) * t * t * t)
        }));
    }
    out.extend(points.last());
    out
}
