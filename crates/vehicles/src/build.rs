//! Mesh construction: beveled sheets, swept beads, bent tubes, and turned and
//! lofted solids.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use rtd_render::{MaterialId, MeshData, facing, srgb};

use crate::palette::{Mat, texture_scale};
use crate::patch::{Flat, Patch};
use crate::region::{Contour, Region, area};
use crate::skin::Sheet;

/// Rounded border that drops from a sheet's edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rim {
    /// Radius of the rounded edge; the sheet grows by this much.
    pub bevel: f32,
    /// How far the border reaches below the sheet.
    pub depth: f32,
}

pub fn rim(bevel: f32, depth: f32) -> Rim {
    Rim { bevel, depth }
}

/// Accumulates geometry with the current material, tint, and transform.
pub struct Builder {
    pub mesh: MeshData,
    pub mat: Mat,
    pub color: [u8; 4],
    /// Sky seen by new vertices; see `MeshData::occlusion`.
    pub sky: u8,
    /// 1 for the cab view; lower values use fewer segments.
    pub detail: f32,
    /// Livery image that painted sheets on a charted patch take UVs from.
    pub sheet: Option<Sheet>,
    /// Distance from the front bumper to the front of the section.
    pub offset: f32,
    /// See `Interior::rails`.
    pub rails: Vec<[Vec3; 2]>,
    xf: Affine3A,
}

impl Builder {
    pub fn new(detail: f32) -> Self {
        Self {
            mesh: MeshData::new(),
            mat: Mat::Paint,
            color: [255; 4],
            sky: 255,
            detail,
            sheet: None,
            offset: 0.0,
            rails: Vec::new(),
            xf: Affine3A::IDENTITY,
        }
    }

    /// Selects the material, and an sRGB `0xRRGGBB` tint.
    pub fn set(&mut self, mat: Mat, color: u32) -> &mut Self {
        self.mat = mat;
        self.color = rgb(match mat {
            Mat::Satin | Mat::Matte | Mat::Rubber => plastic(color),
            _ => color,
        });
        self
    }

    /// Starts a clear pane indoors, which mirrors the dark cab on both
    /// faces.  Returns the share of the sky to restore afterward.
    pub fn pane(&mut self) -> u8 {
        self.set(Mat::Clear, 0xffffff);
        std::mem::replace(&mut self.sky, 10)
    }

    /// Runs `f` with `xf` applied to everything `f` adds.
    pub fn within(&mut self, xf: Affine3A, f: impl FnOnce(&mut Self)) {
        let old = self.xf;
        self.xf = old * xf;
        f(self);
        self.xf = old;
    }

    /// Marks a path for hands to hold.
    pub fn rail(&mut self, points: &[Vec3]) {
        let at = |p: Vec3| self.xf.transform_point3(p);
        let ends = points.windows(2).map(|w| [at(w[0]), at(w[1])]);
        self.rails.extend(ends);
    }

    /// Adds the same geometry on the left and on the right.
    pub fn mirrored(&mut self, mut f: impl FnMut(&mut Self)) {
        f(self);
        self.within(Affine3A::from_scale(Vec3::new(1.0, -1.0, 1.0)), f);
    }

    /// Scales a segment count by the level of detail.
    pub fn segs(&self, full: u32, least: u32) -> u32 {
        ((full as f32 * self.detail).round() as u32).max(least)
    }

    pub fn vertex(&mut self, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
        let p = self.xf.transform_point3(p);
        let m = Mat3::from(self.xf.matrix3);
        let n = (m.inverse().transpose() * n).normalize_or(Vec3::Z);
        let uv = if self.mat == Mat::Paint {
            Sheet::BASE
        } else {
            uv * texture_scale(self.mat)
        };
        let i = self.mesh.vertex(p, n, uv);
        self.mesh.colors[i as usize] = self.color;
        self.mesh.occlusion[i as usize] = self.sky;
        i
    }

    /// Moves a painted vertex to layout point `p` of the livery image.
    fn chart(&mut self, vertex: u32, patch: &dyn Patch, p: Vec2) {
        if self.mat != Mat::Paint {
            return;
        }
        if let (Some(sheet), Some((chart, q))) = (&self.sheet, patch.chart(p)) {
            let along = Vec2::new(chart.along(self.offset), 0.0);
            self.mesh.uvs[vertex as usize] = sheet.uv(chart, q + along);
        }
    }

    pub fn faces(&mut self, indices: &[u32]) {
        let id = MaterialId(self.mat as u32);
        if self.xf.matrix3.determinant() < 0.0 {
            let mut flipped = indices.to_vec();
            for t in flipped.as_chunks_mut::<3>().0 {
                t.swap(1, 2);
            }
            self.mesh.triangles(id, &flipped);
        } else {
            self.mesh.triangles(id, indices);
        }
    }

    /// Flat quad, counterclockwise, with UVs over 0..1 and v down, for
    /// screens, labels, and mirrors.
    pub fn picture(&mut self, p: [Vec3; 4], uv: [Vec2; 2]) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Z);
        let [a, b] = uv;
        let uvs = [Vec2::new(a.x, b.y), b, Vec2::new(b.x, a.y), a];
        let i: [u32; 4] = std::array::from_fn(|k| self.vertex(p[k], n, uvs[k]));
        self.faces(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }

    pub fn quad(&mut self, p: [Vec3; 4]) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Z);
        let (w, h) = (p[0].distance(p[1]), p[0].distance(p[3]));
        let uvs = [
            Vec2::ZERO,
            Vec2::new(w, 0.0),
            Vec2::new(w, h),
            Vec2::new(0.0, h),
        ];
        let i: [u32; 4] = std::array::from_fn(|k| self.vertex(p[k], n, uvs[k]));
        self.faces(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }

    /// Covers `region` with a sheet `lift` above the patch.  UVs are the
    /// layout coordinates.
    pub fn sheet(&mut self, patch: &dyn Patch, region: &Region, lift: f32, rim: Rim) {
        self.sheet_facing(patch, region, lift, rim, false);
    }

    /// Like [`Builder::sheet`], seen from below the patch.
    pub fn lining(&mut self, patch: &dyn Patch, region: &Region, lift: f32) {
        self.sheet_facing(patch, region, lift, Rim::default(), true);
    }

    fn sheet_facing(
        &mut self,
        patch: &dyn Patch,
        region: &Region,
        lift: f32,
        rim: Rim,
        back: bool,
    ) {
        if region.is_empty() {
            return;
        }
        let (min, max) = region.bounds();
        let mut knots = patch.knots(min, max);
        if self.detail < 0.5 {
            for k in &mut knots {
                thin(k, if self.detail < 0.2 { 4 } else { 2 });
            }
        }
        let (points, indices) = region.triangulate();
        let (points, indices) = slice(points, indices, &knots);
        let sign = if back { -1.0 } else { 1.0 };
        let base = self.mesh.positions.len() as u32;
        for &p in &points {
            let n = patch.normal(p);
            let i = self.vertex(patch.at(p) + n * lift, n * sign, p);
            self.chart(i, patch, p);
        }
        let flip = patch.right_handed() == back;
        let idx: Vec<u32> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| if flip { [t[0], t[2], t[1]] } else { *t })
            .map(|i| i + base)
            .collect();
        self.faces(&idx);
        if rim.depth > 0.0 && self.detail > 0.2 {
            let b = rim.bevel;
            for c in region.contours() {
                if b > 0.0 && self.detail > 0.6 {
                    self.bead_smooth(
                        patch,
                        c,
                        true,
                        &[
                            (Vec2::new(0.0, lift), Vec2::Y),
                            (Vec2::new(b * 0.7, lift - b * 0.3), Vec2::splat(0.7)),
                            (Vec2::new(b, lift - b), Vec2::X),
                            (Vec2::new(b, lift - rim.depth.max(b)), Vec2::X),
                        ],
                        &knots,
                    );
                } else {
                    self.bead_smooth(
                        patch,
                        c,
                        true,
                        &[
                            (Vec2::new(0.0, lift), Vec2::X),
                            (Vec2::new(0.0, lift - rim.depth), Vec2::X),
                        ],
                        &knots,
                    );
                }
            }
        }
    }

    /// Sweeps `profile` along a path on the patch.  Profile x points away
    /// from the material (right of the path), and y is the height above the
    /// patch.  List the points from the material, over the top, and down on
    /// the far side.
    pub fn bead(&mut self, patch: &dyn Patch, path: &[Vec2], closed: bool, profile: &[Vec2]) {
        let (mut min, mut max) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for &p in path {
            min = min.min(p);
            max = max.max(p);
        }
        let mut knots = patch.knots(min - Vec2::splat(0.01), max + Vec2::splat(0.01));
        if self.detail < 0.5 {
            knots.iter_mut().for_each(|k| thin(k, 2));
        }
        // Creases sharper than 50 degrees stay sharp.
        let n = profile.len();
        let dir: Vec<Vec2> = (0..n - 1)
            .map(|i| (profile[i + 1] - profile[i]).normalize_or(Vec2::X))
            .collect();
        let up = |d: Vec2| Vec2::new(-d.y, d.x);
        let mut run = vec![(profile[0], up(dir[0]))];
        for i in 1..n {
            if i == n - 1 {
                run.push((profile[i], up(dir[i - 1])));
            } else if dir[i - 1].dot(dir[i]) > 0.64 {
                run.push((profile[i], (up(dir[i - 1]) + up(dir[i])).normalize()));
            } else {
                run.push((profile[i], up(dir[i - 1])));
                self.bead_smooth(patch, path, closed, &run, &knots);
                run = vec![(profile[i], up(dir[i]))];
            }
        }
        self.bead_smooth(patch, path, closed, &run, &knots);
    }

    fn bead_smooth(
        &mut self,
        patch: &dyn Patch,
        path: &[Vec2],
        closed: bool,
        profile: &[(Vec2, Vec2)],
        knots: &[Vec<f32>; 2],
    ) {
        let path = divide(path, closed, knots);
        let n = path.len();
        if n < 2 {
            return;
        }
        let side = |a: Vec2, b: Vec2| {
            let d = (b - a).normalize_or_zero();
            Vec2::new(d.y, -d.x)
        };
        let base = self.mesh.positions.len() as u32;
        let count = if closed { n + 1 } else { n };
        let mut along = 0.0;
        for i in 0..count {
            let k = i % n;
            let prev = if closed || k > 0 {
                Some(side(path[(k + n - 1) % n], path[k]))
            } else {
                None
            };
            let next = if closed || k + 1 < n {
                Some(side(path[k], path[(k + 1) % n]))
            } else {
                None
            };
            let out = match (prev, next) {
                (Some(a), Some(b)) => {
                    let m = (a + b).normalize_or(a);
                    m / m.dot(a).max(0.45)
                }
                (Some(a), None) | (None, Some(a)) => a,
                _ => Vec2::X,
            };
            if i > 0 {
                along += path[k].distance(path[i - 1]);
            }
            let mut across = 0.0;
            for (j, (q, dir)) in profile.iter().enumerate() {
                if j > 0 {
                    across += q.distance(profile[j - 1].0);
                }
                let p = path[k] + out * q.x;
                let up = patch.normal(p);
                let away = (patch.at(p + out * 1e-3) - patch.at(p)).normalize_or(up);
                let normal = away * dir.x + up * dir.y;
                let i = self.vertex(patch.at(p) + up * q.y, normal, Vec2::new(along, across));
                self.chart(i, patch, p);
            }
        }
        let m = profile.len() as u32;
        let mut idx = Vec::new();
        for i in 0..count as u32 - 1 {
            for j in 0..m - 1 {
                let a = base + i * m + j;
                let (b, c, d) = (a + 1, a + m + 1, a + m);
                if patch.right_handed() {
                    idx.extend([a, b, c, a, c, d]);
                } else {
                    idx.extend([a, c, b, a, d, c]);
                }
            }
        }
        self.faces(&idx);
    }

    /// Round tube along `path`.
    pub fn tube(&mut self, path: &[Vec3], radius: f32, sides: u32) {
        let sides = self.segs(sides, 4);
        let ring: Vec<Vec2> = (0..sides)
            .map(|i| Vec2::from_angle(i as f32 / sides as f32 * TAU) * radius)
            .collect();
        self.pipe(path, &ring, true);
    }

    /// Sweeps a closed cross-section along `path`, with flat ends.  Section x
    /// and y are the frame's side and up directions.  `smooth` rounds the
    /// section's corners.
    pub fn pipe(&mut self, path: &[Vec3], section: &[Vec2], smooth: bool) {
        let n = path.len();
        if n < 2 {
            return;
        }
        let dir = |i: usize| {
            let a = path[i.saturating_sub(1)];
            let b = path[(i + 1).min(n - 1)];
            (b - a).normalize_or(Vec3::X)
        };
        let m = section.len();
        let mut section = section.to_vec();
        if area(&section) < 0.0 {
            section.reverse();
        }
        let mut frame = facing(
            dir(0),
            if dir(0).z.abs() > 0.99 {
                Vec3::X
            } else {
                Vec3::Z
            },
        );
        let mut last = dir(0);
        let mut rings = Vec::new();
        let mut along = 0.0;
        let starts: Vec<(Vec2, Vec2)> = if smooth {
            (0..=m)
                .map(|j| {
                    let p = section[j % m];
                    let d = section[(j + 1) % m] - section[(j + m - 1) % m];
                    (p, Vec2::new(d.y, -d.x).normalize_or(Vec2::X))
                })
                .collect()
        } else {
            (0..m)
                .flat_map(|j| {
                    let (a, b) = (section[j], section[(j + 1) % m]);
                    let d = b - a;
                    let n = Vec2::new(d.y, -d.x).normalize_or(Vec2::X);
                    [(a, n), (b, n)]
                })
                .collect()
        };
        let mut ends = Vec::new();
        for i in 0..n {
            let d = dir(i);
            frame = Quat::from_rotation_arc(last, d) * frame;
            last = d;
            if i > 0 {
                along += path[i].distance(path[i - 1]);
            }
            // Widen miters so that bends keep their thickness.
            let seg = (path[(i + 1).min(n - 1)] - path[i]).normalize_or(d);
            let stretch = 1.0 / seg.dot(d).max(0.6);
            let side = frame * Vec3::Y;
            let up = frame * Vec3::Z;
            let bend = if i > 0 && i + 1 < n {
                ((path[i + 1] - path[i]).normalize_or(d) - (path[i] - path[i - 1]).normalize_or(d))
                    .normalize_or_zero()
            } else {
                Vec3::ZERO
            };
            let place = |q: Vec2| {
                let o = side * q.x + up * q.y;
                path[i] + o + bend * o.dot(bend) * (stretch - 1.0)
            };
            let base = self.mesh.positions.len() as u32;
            let mut across = 0.0;
            for (j, &(p, nn)) in starts.iter().enumerate() {
                if j > 0 {
                    across += p.distance(starts[j - 1].0);
                }
                self.vertex(place(p), side * nn.x + up * nn.y, Vec2::new(along, across));
            }
            rings.push(base);
            if i == 0 || i == n - 1 {
                ends.push((section.iter().map(|&q| place(q)).collect::<Vec<_>>(), d));
            }
        }
        let mut idx = Vec::new();
        for w in rings.windows(2) {
            let step = if smooth { 1 } else { 2 };
            for j in (0..starts.len() as u32 - 1).step_by(step) {
                let (a, b, c, d) = (w[0] + j, w[0] + j + 1, w[1] + j + 1, w[1] + j);
                idx.extend([a, b, c, a, c, d]);
            }
        }
        self.faces(&idx);
        for (k, (pts, d)) in ends.into_iter().enumerate() {
            let n = if k == 0 { -d } else { d };
            let base = self.mesh.positions.len() as u32;
            for p in &pts {
                self.vertex(*p, n, Vec2::ZERO);
            }
            let mut idx = Vec::new();
            for j in 1..pts.len() as u32 - 1 {
                if k == 0 {
                    idx.extend([base, base + j + 1, base + j]);
                } else {
                    idx.extend([base, base + j, base + j + 1]);
                }
            }
            self.faces(&idx);
        }
    }

    /// Box with rounded edges of `radius`.
    pub fn block(&mut self, min: Vec3, max: Vec3, radius: f32) {
        let half = (max - min) * 0.5;
        let c = (min + max) * 0.5;
        let r = radius.min(half.min_element() * 0.98);
        if r <= 0.0 || self.detail < 0.35 {
            for (n, u, v) in [
                (Vec3::X, Vec3::Y, Vec3::Z),
                (Vec3::NEG_X, Vec3::NEG_Y, Vec3::Z),
                (Vec3::Y, Vec3::NEG_X, Vec3::Z),
                (Vec3::NEG_Y, Vec3::X, Vec3::Z),
                (Vec3::Z, Vec3::X, Vec3::Y),
                (Vec3::NEG_Z, Vec3::X, Vec3::NEG_Y),
            ] {
                let o = c + n * half;
                let (u, v) = (u * half, v * half);
                self.quad([o - u - v, o + u - v, o + u + v, o - u + v]);
            }
            return;
        }
        // Three vertices per corner, one on each face, joined by bevels.
        let base = self.mesh.positions.len() as u32;
        let signs = |i: usize| {
            Vec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            )
        };
        for i in 0..8 {
            let s = signs(i);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                let p = c + s * (half - (Vec3::ONE - axis) * r);
                let q = p - c;
                let uv = if axis == Vec3::Z {
                    q.truncate()
                } else {
                    Vec2::new(q.x + q.y, q.z)
                };
                self.vertex(p, axis * s, uv);
            }
        }
        let v = |corner: usize, axis: usize| base + (corner * 3 + axis) as u32;
        let mut idx = Vec::new();
        let mut tri = |a: u32, b: u32, d: u32, pa: Vec3, pb: Vec3, pd: Vec3, n: Vec3| {
            if (pb - pa).cross(pd - pa).dot(n) >= 0.0 {
                idx.extend([a, b, d]);
            } else {
                idx.extend([a, d, b]);
            }
        };
        let pos = |corner: usize, axis: usize| {
            let a = [Vec3::X, Vec3::Y, Vec3::Z][axis];
            signs(corner) * (half - (Vec3::ONE - a) * r)
        };
        for axis in 0..3 {
            let (b1, b2) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            for side in [0, 1 << axis] {
                let k = [side, side | b1, side | b1 | b2, side | b2];
                let n = signs(side) * [Vec3::X, Vec3::Y, Vec3::Z][axis];
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let q = t.map(|i| (v(k[i], axis), pos(k[i], axis)));
                    tri(q[0].0, q[1].0, q[2].0, q[0].1, q[1].1, q[2].1, n);
                }
            }
            // Edges run along `axis`, between the two other faces.
            let (f1, f2) = ((axis + 1) % 3, (axis + 2) % 3);
            for e in [0, b1, b2, b1 | b2] {
                let (p, q) = (e, e | 1 << axis);
                let s = signs(e);
                let mut n = Vec3::ZERO;
                n[f1] = s[f1];
                n[f2] = s[f2];
                let c4 = [(p, f1), (q, f1), (q, f2), (p, f2)];
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let w = t.map(|i| (v(c4[i].0, c4[i].1), pos(c4[i].0, c4[i].1)));
                    tri(w[0].0, w[1].0, w[2].0, w[0].1, w[1].1, w[2].1, n);
                }
            }
        }
        for i in 0..8 {
            let w = [0, 1, 2].map(|a| (v(i, a), pos(i, a)));
            tri(w[0].0, w[1].0, w[2].0, w[0].1, w[1].1, w[2].1, signs(i));
        }
        self.faces(&idx);
    }

    /// Turns `profile`, points of (radius, height), around the axis from
    /// `origin` along `axis`.  The surface is on the left of the profile's
    /// direction seen with the axis up and the radius right, i.e., list a
    /// solid's outline from the bottom up.
    pub fn lathe(&mut self, origin: Vec3, axis: Vec3, profile: &[(f32, f32)], sides: u32) {
        let sides = self.segs(sides, 6);
        self.lathe_exact(origin, axis, profile, sides, 0.0);
    }

    pub fn lathe_exact(
        &mut self,
        origin: Vec3,
        axis: Vec3,
        profile: &[(f32, f32)],
        sides: u32,
        phase: f32,
    ) {
        let axis = axis.normalize();
        let (u, v) = axis.any_orthonormal_pair();
        let pts: Vec<Vec2> = profile.iter().map(|&(r, h)| Vec2::new(r, h)).collect();
        let n = pts.len();
        let dirs: Vec<Vec2> = (0..n - 1)
            .map(|i| (pts[i + 1] - pts[i]).normalize_or(Vec2::Y))
            .collect();
        let out = |d: Vec2| Vec2::new(d.y, -d.x);
        for i in 0..n - 1 {
            let smooth = |j: usize| {
                let (a, b) = (dirs[j - 1], dirs[j]);
                (a.dot(b) > 0.7).then(|| (out(a) + out(b)).normalize())
            };
            let na = if i > 0 { smooth(i) } else { None }.unwrap_or(out(dirs[i]));
            let nb = if i + 2 < n { smooth(i + 1) } else { None }.unwrap_or(out(dirs[i]));
            let base = self.mesh.positions.len() as u32;
            for k in 0..=sides {
                let a = phase + k as f32 / sides as f32 * TAU;
                let d = u * a.cos() + v * a.sin();
                for (p, m) in [(pts[i], na), (pts[i + 1], nb)] {
                    self.vertex(
                        origin + d * p.x + axis * p.y,
                        d * m.x + axis * m.y,
                        Vec2::new(a * p.x.max(0.01), p.y),
                    );
                }
            }
            let mut idx = Vec::new();
            for k in 0..sides {
                let q = base + k * 2;
                if pts[i].x > 1e-6 {
                    idx.extend([q, q + 2, q + 1]);
                }
                if pts[i + 1].x > 1e-6 {
                    idx.extend([q + 2, q + 3, q + 1]);
                }
            }
            self.faces(&idx);
        }
    }

    pub fn cylinder(&mut self, a: Vec3, b: Vec3, radius: f32, sides: u32) {
        let h = a.distance(b);
        let c = (radius * 0.12).min(0.003).min(h * 0.3);
        let full = [
            (0.0, 0.0),
            (radius - c, 0.0),
            (radius, c),
            (radius, h - c),
            (radius - c, h),
            (0.0, h),
        ];
        if self.detail > 0.6 {
            self.lathe(a, b - a, &full, sides);
        } else {
            self.lathe(
                a,
                b - a,
                &[(0.0, 0.0), (radius, 0.0), (radius, h), (0.0, h)],
                sides,
            );
        }
    }

    /// Smooth skin through `rows` of points, all of one length.  The front is
    /// where rows advance to the left of the points' direction.
    pub fn grid(&mut self, rows: &[Vec<Vec3>], uvs: impl Fn(usize, usize) -> Vec2) {
        let (r, c) = (rows.len(), rows[0].len());
        let base = self.mesh.positions.len() as u32;
        let wrap = rows.iter().all(|w| w[0].distance(w[c - 1]) < 1e-5);
        for i in 0..r {
            for j in 0..c {
                let (j0, j1) = if wrap {
                    ((j + c - 2) % (c - 1), (j + 1) % (c - 1))
                } else {
                    (j.saturating_sub(1), (j + 1).min(c - 1))
                };
                let across = rows[i][j1] - rows[i][j0];
                let along = rows[(i + 1).min(r - 1)][j] - rows[i.saturating_sub(1)][j];
                let n = across.cross(along).normalize_or(Vec3::Z);
                self.vertex(rows[i][j], n, uvs(i, j));
            }
        }
        let mut idx = Vec::new();
        for i in 0..r as u32 - 1 {
            for j in 0..c as u32 - 1 {
                let a = base + i * c as u32 + j;
                let (b, d) = (a + 1, a + c as u32);
                idx.extend([a, b, d + 1, a, d + 1, d]);
            }
        }
        self.faces(&idx);
    }

    /// Flat panel with thickness: `region` in the frame's x and y, raised to
    /// `height`.
    pub fn plate(&mut self, frame: &Flat, region: &Region, height: f32, bevel: f32) {
        self.sheet(frame, region, height, rim(bevel, height));
    }
}

/// Raises an sRGB color to what black plastic, paint, and rubber return: about
/// 4% of the light.  Photos of cabs, exposed for the street, show less.
/// Leaves near-black alone, which stands for the inside of a hole.
pub fn plastic(hex: u32) -> u32 {
    const LEAST: f32 = 0.034;
    if srgb(hex)[1] < 0.0036 {
        return hex;
    }
    srgb(hex).iter().fold(0, |out, c| {
        let c = LEAST + c * (1.0 - LEAST);
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        out << 8 | (c * 255.0).round() as u32
    })
}

pub fn rgb(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

/// Polyline with its corners rounded to `radius`.
pub fn fillet(points: &[Vec3], radius: f32, segments: u32) -> Vec<Vec3> {
    let n = points.len();
    let mut out = vec![points[0]];
    for i in 1..n - 1 {
        let (a, p, b) = (points[i - 1], points[i], points[i + 1]);
        let (u, v) = ((a - p).normalize(), (b - p).normalize());
        let angle = u.angle_between(v);
        if angle > PI - 0.02 {
            out.push(p);
            continue;
        }
        let half = (angle * 0.5).tan();
        let t = (radius / half)
            .min(a.distance(p) * 0.49)
            .min(b.distance(p) * 0.49);
        let r = t * half;
        let center = p + (u + v).normalize() * (r / (angle * 0.5).sin());
        let (s, e) = (p + u * t - center, p + v * t - center);
        let turn = Quat::from_rotation_arc(s.normalize(), e.normalize());
        for k in 0..=segments {
            let q = Quat::IDENTITY.slerp(turn, k as f32 / segments as f32);
            out.push(center + q * s);
        }
    }
    out.push(points[n - 1]);
    out
}

/// Keeps every `n`th knot.
fn thin(k: &mut Vec<f32>, n: usize) {
    k.sort_by(f32::total_cmp);
    let mut i = 0;
    k.retain(|_| {
        i += 1;
        i % n == 0
    });
}

/// Splits triangles along the knot lines.  The pieces stay whole polygons
/// until the last cut, since fans cut again and again multiply.
fn slice(mut points: Vec<Vec2>, indices: Vec<u32>, knots: &[Vec<f32>; 2]) -> (Vec<Vec2>, Vec<u32>) {
    use std::collections::HashMap;
    const EPS: f32 = 1e-5;
    let mut polys: Vec<Vec<u32>> = indices.chunks(3).map(<[u32]>::to_vec).collect();
    for axis in 0..2 {
        for &k in &knots[axis] {
            let mut cuts: HashMap<(u32, u32), u32> = HashMap::new();
            let mut out = Vec::with_capacity(polys.len());
            for poly in polys {
                let d: Vec<f32> = poly
                    .iter()
                    .map(|&i| {
                        let v = points[i as usize][axis] - k;
                        if v.abs() < EPS { 0.0 } else { v }
                    })
                    .collect();
                if d.iter().all(|&v| v >= 0.0) || d.iter().all(|&v| v <= 0.0) {
                    out.push(poly);
                    continue;
                }
                let n = poly.len();
                let (mut low, mut high) = (Vec::new(), Vec::new());
                for i in 0..n {
                    let j = (i + 1) % n;
                    if d[i] <= 0.0 {
                        low.push(poly[i]);
                    }
                    if d[i] >= 0.0 {
                        high.push(poly[i]);
                    }
                    if d[i] * d[j] < 0.0 {
                        let key = (poly[i].min(poly[j]), poly[i].max(poly[j]));
                        let cut = *cuts.entry(key).or_insert_with(|| {
                            let (a, b) = (points[key.0 as usize], points[key.1 as usize]);
                            let mut p = a + (b - a) * ((k - a[axis]) / (b[axis] - a[axis]));
                            p[axis] = k;
                            points.push(p);
                            points.len() as u32 - 1
                        });
                        low.push(cut);
                        high.push(cut);
                    }
                }
                out.extend([low, high]);
            }
            polys = out;
        }
    }
    let mut out = Vec::new();
    for p in polys {
        // Fan from the vertex that gives the fattest triangles.
        let n = p.len();
        let at = |i: usize| points[p[i % n] as usize];
        let worst = |o: usize| {
            (1..n - 1)
                .map(|i| (at(o + i) - at(o)).perp_dot(at(o + i + 1) - at(o)).abs())
                .fold(f32::INFINITY, f32::min)
        };
        let o = (0..n)
            .max_by(|&a, &b| worst(a).total_cmp(&worst(b)))
            .unwrap_or(0);
        for i in 1..n - 1 {
            out.extend([p[o], p[(o + i) % n], p[(o + i + 1) % n]]);
        }
    }
    (points, out)
}

/// Adds the points where a path crosses the knot lines.
fn divide(path: &[Vec2], closed: bool, knots: &[Vec<f32>; 2]) -> Contour {
    let n = path.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = path[i];
        out.push(a);
        if i + 1 == n && !closed {
            break;
        }
        let b = path[(i + 1) % n];
        let mut ts: Vec<f32> = (0..2)
            .flat_map(|axis| {
                knots[axis]
                    .iter()
                    .map(move |k| (k - a[axis]) / (b[axis] - a[axis]))
            })
            .filter(|t| *t > 1e-3 && *t < 1.0 - 1e-3)
            .collect();
        ts.sort_by(f32::total_cmp);
        ts.dedup_by(|p, q| (*p - *q).abs() < 1e-3);
        out.extend(ts.into_iter().map(|t| a.lerp(b, t)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle must wind the same way as the vertex normals.
    fn check(b: &Builder) {
        assert!(!b.mesh.indices.is_empty());
        let m = &b.mesh;
        for t in m.indices.as_chunks::<3>().0 {
            let [p, q, r] = t.map(|i| m.positions[i as usize]);
            let n = (q - p).cross(r - p);
            if n.length() < 1e-9 {
                continue;
            }
            let avg: Vec3 = t.iter().map(|&i| m.normals[i as usize]).sum();
            assert!(n.dot(avg) > 0.0, "{p} {q} {r}: {n} against {avg}");
        }
    }

    #[test]
    fn solids_face_outward() {
        let mut b = Builder::new(1.0);
        b.block(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 3.0, 2.5), 0.05);
        let c = Vec3::new(0.0, 1.5, 2.25);
        for (p, n) in b.mesh.positions.iter().zip(&b.mesh.normals) {
            assert!((*p - c).dot(*n) > 0.0);
        }
        b.cylinder(Vec3::ZERO, Vec3::X, 0.2, 12);
        b.tube(
            &fillet(&[Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 1.0, 1.0)], 0.2, 5),
            0.02,
            8,
        );
        b.mirrored(|b| b.block(Vec3::ZERO, Vec3::ONE, 0.0));
        check(&b);
    }

    #[test]
    fn sheets_and_beads_face_away_from_the_patch() {
        let shell = crate::bus::gillig::shell(12.4);
        for detail in [1.0, 0.4] {
            let mut b = Builder::new(detail);
            let hole = Region::rounded(Vec2::new(3.0, 1.2), Vec2::new(4.0, 2.2), 0.08, 4);
            let r = Region::rect(Vec2::new(-1.0, 0.3), Vec2::new(5.0, shell.rim())).minus(&hole);
            for right in [true, false] {
                let side = shell.side_patch(right);
                b.sheet(&side, &r, 0.0, rim(0.002, 0.01));
                let c = r.shapes[0][1].clone();
                b.bead(
                    &side,
                    &c,
                    true,
                    &[
                        Vec2::new(-0.02, 0.0),
                        Vec2::new(-0.02, 0.01),
                        Vec2::new(0.02, 0.01),
                        Vec2::new(0.02, -0.01),
                    ],
                );
            }
            check(&b);
        }
    }
}
