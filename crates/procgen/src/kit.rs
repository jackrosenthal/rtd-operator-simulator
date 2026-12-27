//! Geometry helpers shared by buildings, landmarks, stations, and furniture.
//!
//! A [`Builder`] collects triangles by material.  Flat work happens on a
//! [`Frame`], e.g., a wall: `u` runs right, `v` runs up, and `d` comes out of
//! the wall toward the viewer.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, DVec3, Vec2, Vec3, Vec4};
use rtd_core::world::Polygon;
use rtd_render::{MaterialId, MeshData, Section, Surface};

/// sRGB, with an alpha that means what `MeshData::colors` says.
pub type Color = [u8; 4];
pub const WHITE: Color = [255; 4];

pub const fn rgb(hex: u32) -> Color {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

/// Scales brightness, keeping alpha.
/// Like `f32::clamp`, but takes the middle of a range that is inside out, which
/// is where a door on a narrow wall belongs.
pub trait Within {
    fn within(self, low: f32, high: f32) -> f32;
}

impl Within for f32 {
    fn within(self, low: f32, high: f32) -> f32 {
        if low > high {
            (low + high) / 2.0
        } else {
            self.clamp(low, high)
        }
    }
}

pub fn shade(c: Color, k: f32) -> Color {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8)
}

/// Material with a vertex tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub mat: MaterialId,
    pub color: Color,
}

impl Skin {
    pub const fn new(mat: MaterialId, color: Color) -> Self {
        Self { mat, color }
    }

    pub fn shaded(self, k: f32) -> Self {
        Self::new(self.mat, shade(self.color, k))
    }

    /// Wall which the shader divides by joints, and which stands on a base
    /// course.  UVs must be meters from the left end and from the foot of the
    /// wall; `ground` is the height which the ground covers.
    pub fn clad(self, c: Cladding, ground: f32) -> Self {
        let step = |h: f32| (h / FOOT_STEP).ceil().clamp(1.0, 7.0) as u8;
        let foot = if c.foot > 0.0 {
            step(c.foot + ground.max(0.0))
        } else {
            0
        };
        let [r, g, b, _] = self.color;
        let rule = c.joints as u8 | (foot << 3) | (u8::from(c.painted) << 6);
        Self::new(self.mat, [r, g, b, CLAD + rule])
    }

    /// The same wall without joints, e.g., between windows.
    pub fn unjointed(self) -> Self {
        let [r, g, b, a] = self.color;
        if !(CLAD..CLAD + 128).contains(&a) {
            return self;
        }
        Self::new(self.mat, [r, g, b, CLAD + ((a - CLAD) & !7)])
    }

    /// Meters between the joints along and up the wall; 0 for no joints.
    pub fn spacing(self) -> Vec2 {
        let a = self.color[3];
        let joints = if (CLAD..CLAD + 128).contains(&a) {
            (a - CLAD) & 7
        } else {
            0
        };
        SPACING[usize::from(joints).min(SPACING.len() - 1)]
    }

    /// The same material without joints and without a base course, for faces
    /// whose UVs are not those of a wall.
    pub fn bare(self) -> Self {
        let [r, g, b, _] = self.color;
        Self::new(self.mat, [r, g, b, 255])
    }
}

/// Added to the rule of a clad wall in the alpha of the vertex color.
const CLAD: u8 = 100;
/// Alpha of curbs, whose joints the shader draws like those of a wall.
pub const CURB: u8 = CLAD + 6;
/// Alpha of worn concrete at the edge of a platform.  UVs are in meters, along
/// the edge, and up from the top, so negative on the face.
pub const EDGE: u8 = CLAD + 7;
/// Alpha of gutters.  UVs are in meters, along the street, and from the foot of
/// the curb, negative toward the street.
pub const GUTTER: u8 = CLAD + 14;
/// Meters per step of a base course's height.
const FOOT_STEP: f32 = 0.35;

/// Spacing of each of the [`Joints`]; `cladding` in `material.wgsl` has a copy.
const SPACING: [Vec2; 6] = [
    Vec2::ZERO,
    Vec2::new(6.4, 0.0),
    Vec2::new(3.6, 3.0),
    Vec2::new(3.2, 1.6),
    Vec2::new(7.3, 2.4),
    Vec2::new(2.4, 3.8),
];

/// Joints between parts of a wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Joints {
    #[default]
    None,
    /// Control joints in long walls of brick or block.
    Masonry,
    /// Grid of metal beads in stucco.
    Stucco,
    /// Panels cast in a factory.
    Precast,
    /// Wide panels cast on the site, with grooves.
    TiltUp,
    /// Narrow panels a whole story tall.
    Upright,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cladding {
    pub joints: Joints,
    /// Height of the base course above the ground; 0 for walls without one.
    pub foot: f32,
    /// Whether the base is dark paint, rather than concrete.
    pub painted: bool,
}

impl From<MaterialId> for Skin {
    fn from(mat: MaterialId) -> Self {
        Self::new(mat, WHITE)
    }
}

impl From<Surface> for Skin {
    fn from(s: Surface) -> Self {
        Self::new(s.into(), WHITE)
    }
}

/// Repeatable random numbers from a position or an index.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Self(seed ^ 0x9e37_79b9_7f4a_7c15);
        r.bits();
        r
    }

    /// Seeds from a world position, to the nearest 25 cm.
    pub fn at(x: f32, y: f32) -> Self {
        let q = |v: f32| (v * 4.0).round() as i64 as u64;
        Self::new(q(x).wrapping_mul(0x9e37_79b1) ^ q(y).wrapping_mul(0xc2b2_ae3d_27d4_eb4f))
    }

    pub fn bits(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.bits() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.bits() % n.max(1) as u64) as usize
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// Plane with axes: `at(u, v, d)` is `o + r*u + up*v + n*d`.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: Vec3,
    pub r: Vec3,
    pub up: Vec3,
    pub n: Vec3,
}

impl Frame {
    /// Vertical wall whose foot runs from `a` to `b`, seen from the side
    /// where `a` is on the left.  Walks around a counterclockwise footprint
    /// face outward.
    pub fn wall(a: Vec3, b: Vec3) -> Self {
        let r = (b - a).with_z(0.0).normalize_or(Vec3::X);
        Self {
            o: a,
            r,
            up: Vec3::Z,
            n: r.cross(Vec3::Z),
        }
    }

    /// Stands at `o` and faces `heading` (radians counterclockwise from
    /// east).
    pub fn facing(o: Vec3, heading: f32) -> Self {
        let n = Vec3::new(heading.cos(), heading.sin(), 0.0);
        Self {
            o,
            r: Vec3::Z.cross(n),
            up: Vec3::Z,
            n,
        }
    }

    /// Lies flat at `o`, with `r` along `heading` and `n` up.
    pub fn ground(o: Vec3, heading: f32) -> Self {
        let r = Vec3::new(heading.cos(), heading.sin(), 0.0);
        Self {
            o,
            r,
            up: Vec3::Z.cross(r),
            n: Vec3::Z,
        }
    }

    pub fn at(&self, u: f32, v: f32, d: f32) -> Vec3 {
        self.o + self.r * u + self.up * v + self.n * d
    }

    pub fn moved(&self, u: f32, v: f32, d: f32) -> Self {
        Self {
            o: self.at(u, v, d),
            ..*self
        }
    }

    /// Same place, seen from behind.
    pub fn flipped(&self) -> Self {
        Self {
            r: -self.r,
            n: -self.n,
            ..*self
        }
    }

    /// Turns about the up axis; positive swings `n` toward `r`.
    pub fn turned(&self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self {
            r: self.r * c - self.n * s,
            n: self.n * c + self.r * s,
            ..*self
        }
    }

    /// The horizontal plane through `at(u, v, d)`, with `n` up and `up`
    /// pointing into the wall.
    pub fn shelf(&self, u: f32, v: f32, d: f32) -> Self {
        Self {
            o: self.at(u, v, d),
            r: self.r,
            up: -self.n,
            n: self.up,
        }
    }
}

/// Faces of a [`Builder::bar`] to leave out.
pub mod skip {
    pub const LEFT: u8 = 1;
    pub const RIGHT: u8 = 2;
    pub const TOP: u8 = 4;
    pub const BOTTOM: u8 = 8;
    pub const BACK: u8 = 16;
    pub const FRONT: u8 = 32;
    pub const ENDS: u8 = LEFT | RIGHT;
    pub const CAPS: u8 = TOP | BOTTOM;
}

/// Mesh under construction.
#[derive(Clone, Debug)]
pub struct Builder {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    tangents: Vec<Vec4>,
    uvs: Vec<Vec2>,
    colors: Vec<Color>,
    occlusion: Vec<u8>,
    groups: Vec<(MaterialId, Vec<u32>)>,
    /// Index into `groups`, plus 1, by material.
    slots: Vec<u16>,
    /// Materials with an image, and the meters per repeat.
    images: Vec<(MaterialId, f32)>,
    /// Sky visibility for new vertices; see `MeshData::occlusion`.
    pub sky: u8,
}

/// Space to clear around a short piece of a street; see [`Builder::carve`].
pub struct Cut {
    pub a: Vec3,
    pub b: Vec3,
    pub half: f32,
    /// Lowest and highest points, from the street.
    pub low: f32,
    pub high: f32,
}

impl Cut {
    /// Outward normals and offsets of the faces.
    fn planes(&self) -> [(Vec3, f32); 6] {
        let r = (self.b - self.a).with_z(0.0).normalize_or(Vec3::X);
        let side = Vec3::new(-r.y, r.x, 0.0);
        // Cuts overlap at bends, and reach through the outer walls.
        let over = 0.6;
        [
            (side, side.dot(self.a) + self.half),
            (-side, -side.dot(self.a) + self.half),
            (r, r.dot(self.b) + over),
            (-r, -r.dot(self.a) + over),
            (Vec3::Z, self.a.z.min(self.b.z) + self.high),
            (-Vec3::Z, -self.a.z.min(self.b.z) - self.low),
        ]
    }
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            tangents: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            occlusion: Vec::new(),
            groups: Vec::new(),
            slots: Vec::new(),
            images: Vec::new(),
            sky: 255,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.groups.iter().map(|g| g.1.len() / 3).sum()
    }

    /// Lifts each vertex by the height of the ground there.
    pub fn drape(&mut self, ground: impl Fn(Vec2) -> f32) {
        for p in &mut self.positions {
            p.z += ground(p.truncate());
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Removes what lies within `cuts` from the triangles added since vertex
    /// `from`.
    pub fn carve(&mut self, from: usize, cuts: &[Cut]) {
        for g in 0..self.groups.len() {
            let list = std::mem::take(&mut self.groups[g].1);
            let mut kept = Vec::with_capacity(list.len());
            for t in list.as_chunks::<3>().0 {
                if (t[0] as usize) < from {
                    kept.extend_from_slice(t);
                    continue;
                }
                let mut pieces = vec![t.to_vec()];
                for c in cuts {
                    let mut left = Vec::new();
                    for poly in pieces {
                        self.outside(poly, c, &mut left);
                    }
                    pieces = left;
                }
                for p in pieces {
                    for k in 2..p.len() {
                        kept.extend([p[0], p[k - 1], p[k]]);
                    }
                }
            }
            self.groups[g].1 = kept;
        }
    }

    /// Splits a convex polygon at the faces of a cut, and keeps the parts
    /// outside.
    fn outside(&mut self, poly: Vec<u32>, c: &Cut, out: &mut Vec<Vec<u32>>) {
        let planes = c.planes();
        let positions = &self.positions;
        let beyond = |(n, d): &(Vec3, f32)| {
            poly.iter()
                .all(|i| n.dot(positions[*i as usize]) - d >= -1e-4)
        };
        if planes.iter().any(beyond) {
            out.push(poly);
            return;
        }
        let mut rest = poly;
        for (n, d) in planes {
            let (mut inner, mut outer) = (Vec::new(), Vec::new());
            for k in 0..rest.len() {
                let (i, j) = (rest[k], rest[(k + 1) % rest.len()]);
                let [a, b] = [i, j].map(|v| n.dot(self.positions[v as usize]) - d);
                if a <= 0.0 {
                    inner.push(i);
                }
                if a >= 0.0 {
                    outer.push(i);
                }
                if a * b < 0.0 {
                    let m = self.between(i, j, a / (a - b));
                    inner.push(m);
                    outer.push(m);
                }
            }
            if outer.len() > 2 {
                out.push(outer);
            }
            if inner.len() < 3 {
                return;
            }
            rest = inner;
        }
    }

    fn between(&mut self, i: u32, j: u32, t: f32) -> u32 {
        let (i, j) = (i as usize, j as usize);
        let sky = self.occlusion[i].max(self.occlusion[j]);
        let sky = std::mem::replace(&mut self.sky, sky);
        let v = self.vertex(
            self.positions[i].lerp(self.positions[j], t),
            self.normals[i]
                .lerp(self.normals[j], t)
                .normalize_or(Vec3::Z),
            self.tangents[i],
            self.uvs[i].lerp(self.uvs[j], t),
            mix(self.colors[i], self.colors[j], t),
        );
        self.sky = sky;
        v
    }

    /// Lets walls use a material with an image like a tiling surface, with UVs in
    /// meters.  Call before the first use of the material.
    pub fn tile_image(&mut self, mat: MaterialId, meters: f32) {
        self.indices(mat, &[]);
        self.images.push((mat, meters));
    }

    fn scale_images(&mut self) {
        for &(mat, meters) in &self.images {
            let group = &self.groups[self.slots[mat.0 as usize] as usize - 1];
            let mut used = group.1.clone();
            used.sort_unstable();
            used.dedup();
            for i in used {
                // Images run down, and UVs in meters up.
                self.uvs[i as usize] /= Vec2::new(meters, -meters);
            }
        }
    }

    pub fn finish(mut self) -> MeshData {
        self.scale_images();
        let (indices, sections) = self.sections();
        MeshData {
            positions: self.positions,
            normals: self.normals,
            tangents: self.tangents,
            uvs: self.uvs,
            colors: self.colors,
            occlusion: self.occlusion,
            indices,
            sections,
            ..Default::default()
        }
    }

    /// Like [`Builder::finish`], but keeps the memory for the next mesh.  Much
    /// faster than to grow a new builder for each of many meshes.
    pub fn take(&mut self) -> MeshData {
        self.scale_images();
        let (indices, sections) = self.sections();
        let mesh = MeshData {
            positions: self.positions.clone(),
            normals: self.normals.clone(),
            tangents: self.tangents.clone(),
            uvs: self.uvs.clone(),
            colors: self.colors.clone(),
            occlusion: self.occlusion.clone(),
            indices,
            sections,
            ..Default::default()
        };
        self.positions.clear();
        self.normals.clear();
        self.tangents.clear();
        self.uvs.clear();
        self.colors.clear();
        self.occlusion.clear();
        self.groups.iter_mut().for_each(|g| g.1.clear());
        mesh
    }

    fn sections(&self) -> (Vec<u32>, Vec<Section>) {
        let mut indices = Vec::with_capacity(self.groups.iter().map(|g| g.1.len()).sum());
        let mut sections = Vec::with_capacity(self.groups.len());
        for (material, list) in self.groups.iter().filter(|g| !g.1.is_empty()) {
            let start = indices.len() as u32;
            indices.extend_from_slice(list);
            sections.push(Section {
                material: *material,
                indices: start..indices.len() as u32,
            });
        }
        (indices, sections)
    }

    /// Runs `f` with a different sky visibility.
    pub fn shaded(&mut self, sky: u8, f: impl FnOnce(&mut Self)) {
        let old = std::mem::replace(&mut self.sky, sky);
        f(self);
        self.sky = old;
    }

    pub fn vertex(&mut self, p: Vec3, n: Vec3, t: Vec4, uv: Vec2, c: Color) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        self.tangents.push(t);
        self.uvs.push(uv);
        self.colors.push(c);
        self.occlusion.push(self.sky);
        self.positions.len() as u32 - 1
    }

    pub fn indices(&mut self, mat: MaterialId, idx: &[u32]) {
        let id = mat.0 as usize;
        if id >= self.slots.len() {
            self.slots.resize(id + 1, 0);
        }
        if self.slots[id] == 0 {
            self.groups.push((mat, Vec::new()));
            self.slots[id] = self.groups.len() as u16;
        }
        self.groups[self.slots[id] as usize - 1]
            .1
            .extend_from_slice(idx);
    }

    /// Counterclockwise quad with texture axes `t` (along `u`) and up.
    fn face(&mut self, s: Skin, p: [Vec3; 4], n: Vec3, t: Vec3, uv: [Vec2; 4]) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&p);
        self.normals.extend_from_slice(&[n; 4]);
        self.tangents.extend_from_slice(&[t.extend(1.0); 4]);
        self.uvs.extend_from_slice(&uv);
        self.colors.extend_from_slice(&[s.color; 4]);
        self.occlusion.extend_from_slice(&[self.sky; 4]);
        self.indices(s.mat, &[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Quad from counterclockwise corners, with UVs in meters: `u` along the
    /// first edge, `v` along the last.
    pub fn quad(&mut self, s: impl Into<Skin>, p: [Vec3; 4]) {
        let (w, h) = (p[0].distance(p[1]), p[0].distance(p[3]));
        self.quad_uv(
            s,
            p,
            [
                Vec2::ZERO,
                Vec2::new(w, 0.0),
                Vec2::new(w, h),
                Vec2::new(0.0, h),
            ],
        );
    }

    pub fn quad_uv(&mut self, s: impl Into<Skin>, p: [Vec3; 4], uv: [Vec2; 4]) {
        let n = (p[2] - p[0]).cross(p[3] - p[1]).normalize_or(Vec3::Z);
        let t = (p[1] - p[0]).normalize_or(Vec3::X);
        self.face(s.into(), p, n, t, uv);
    }

    /// Counterclockwise triangle; UVs in meters along the first edge.
    pub fn tri(&mut self, s: impl Into<Skin>, p: [Vec3; 3]) {
        let s = s.into();
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
        let t = (p[1] - p[0]).normalize_or(Vec3::X);
        let up = n.cross(t);
        let i = p.map(|q| {
            let d = q - p[0];
            self.vertex(q, n, t.extend(1.0), Vec2::new(d.dot(t), d.dot(up)), s.color)
        });
        self.indices(s.mat, &i);
    }

    /// Rectangle on a frame, `d` meters out.  UVs equal the frame's `(u, v)`.
    #[allow(clippy::too_many_arguments)]
    pub fn rect(
        &mut self,
        s: impl Into<Skin>,
        f: &Frame,
        u0: f32,
        u1: f32,
        v0: f32,
        v1: f32,
        d: f32,
    ) {
        self.rect_uv(
            s,
            f,
            [u0, u1, v0, v1],
            d,
            [Vec2::new(u0, v0), Vec2::new(u1, v1)],
        );
    }

    /// Wall `[u0, u1, v0, v1]` that stands on the ground at `v0`, darkened by
    /// splashes along the foot.
    pub fn soiled(&mut self, s: impl Into<Skin>, f: &Frame, r: [f32; 4], d: f32) {
        let s = s.into();
        let [u0, u1, v0, v1] = r;
        let top = v1.min(v0 + 0.8);
        let first = self.colors.len();
        self.rect(s, f, u0, u1, v0, top, d);
        if self.colors.len() == first + 4 {
            let foot = shade(s.color, 0.62);
            self.colors[first] = foot;
            self.colors[first + 1] = foot;
        }
        self.rect(s, f, u0, u1, top, v1, d);
    }

    /// Wall `[u0, u1, v0, v1]` below a coping, which shades the top.  The
    /// shader lets rain run down where the sky is partly hidden.
    pub fn eaved(&mut self, s: impl Into<Skin>, f: &Frame, r: [f32; 4], d: f32) {
        let s = s.into();
        let [u0, u1, v0, v1] = r;
        let low = v0.max(v1 - 0.45);
        let runs = v0.max(v1 - 2.8);
        self.rect(s, f, u0, u1, v0, runs, d);
        let first = self.occlusion.len();
        self.rect(s, f, u0, u1, runs, low, d);
        if self.occlusion.len() == first + 4 {
            let sky = (self.sky as u32 * 4 / 5) as u8;
            self.occlusion[first + 2..].fill(sky);
        }
        let first = self.colors.len();
        self.rect(s, f, u0, u1, low, v1, d);
        if self.colors.len() == first + 4 {
            self.colors[first + 2..].fill(shade(s.color, 0.35));
        }
    }

    /// Like [`Builder::rect`], from the lower-left corner `[r[0], r[1]]` to the
    /// upper right.
    pub fn panel(&mut self, s: impl Into<Skin>, f: &Frame, r: [f32; 4], d: f32) {
        self.rect(s, f, r[0], r[2], r[1], r[3], d);
    }

    /// Rectangle `[u0, u1, v0, v1]` with the UVs of the lower-left and
    /// upper-right corners.
    pub fn rect_uv(&mut self, s: impl Into<Skin>, f: &Frame, r: [f32; 4], d: f32, uv: [Vec2; 2]) {
        if r[1] - r[0] < 1e-4 || r[3] - r[2] < 1e-4 {
            return;
        }
        let p = [
            f.at(r[0], r[2], d),
            f.at(r[1], r[2], d),
            f.at(r[1], r[3], d),
            f.at(r[0], r[3], d),
        ];
        let [a, b] = uv;
        self.face(
            s.into(),
            p,
            f.n,
            f.r,
            [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)],
        );
    }

    /// Rectangle on a frame showing part of an image, with `uv` from the
    /// image's top-left corner to the bottom-right.
    pub fn picture(&mut self, s: impl Into<Skin>, f: &Frame, r: [f32; 4], d: f32, uv: [f32; 4]) {
        self.rect_uv(
            s,
            f,
            r,
            d,
            [Vec2::new(uv[0], uv[3]), Vec2::new(uv[2], uv[1])],
        );
    }

    /// Box on a frame between depths `d0` and `d1`; `omit` lists
    /// [`skip`] faces.
    #[allow(clippy::too_many_arguments)]
    pub fn bar(
        &mut self,
        s: impl Into<Skin>,
        f: &Frame,
        u0: f32,
        u1: f32,
        v0: f32,
        v1: f32,
        d0: f32,
        d1: f32,
        omit: u8,
    ) {
        if u1 - u0 < 1e-4 || v1 - v0 < 1e-4 || d1 - d0 < 1e-4 {
            return;
        }
        let s = s.into();
        if omit & skip::FRONT == 0 {
            self.rect(s, f, u0, u1, v0, v1, d1);
        }
        if omit & skip::BACK == 0 {
            self.rect(s, &f.flipped(), -u1, -u0, v0, v1, -d0);
        }
        let side = |r: Vec3, n: Vec3| Frame { r, n, ..*f };
        if omit & skip::LEFT == 0 {
            let l = Frame {
                o: f.at(u0, 0.0, 0.0),
                ..side(f.n, -f.r)
            };
            self.rect(s, &l, d0, d1, v0, v1, 0.0);
        }
        if omit & skip::RIGHT == 0 {
            let l = Frame {
                o: f.at(u1, 0.0, 0.0),
                ..side(-f.n, f.r)
            };
            self.rect(s, &l, -d1, -d0, v0, v1, 0.0);
        }
        if omit & skip::TOP == 0 {
            let t = Frame {
                o: f.at(0.0, v1, 0.0),
                r: f.r,
                up: -f.n,
                n: f.up,
            };
            self.rect(s, &t, u0, u1, -d1, -d0, 0.0);
        }
        if omit & skip::BOTTOM == 0 {
            let t = Frame {
                o: f.at(0.0, v0, 0.0),
                r: f.r,
                up: f.n,
                n: -f.up,
            };
            self.rect(s, &t, u0, u1, d0, d1, 0.0);
        }
    }

    /// Molding from `u0` to `u1`, with closed ends if `capped`.  `profile`
    /// lists its corners as `(d, v)`, from the bottom at the wall, outward, and
    /// up; bends below 50 degrees shade as curves.
    pub fn sweep(
        &mut self,
        s: impl Into<Skin>,
        f: &Frame,
        [u0, u1]: [f32; 2],
        profile: &[Vec2],
        capped: bool,
    ) {
        if u1 - u0 < 1e-4 || profile.len() < 2 {
            return;
        }
        let s = s.into();
        let at = |u: f32, p: Vec2| f.at(u, p.y, p.x);
        // As long as the face is wide, so that wide faces stay flat.
        let face = |k: usize| -(profile[k + 1] - profile[k]).perp();
        let curved = |k: usize| {
            let [m, n] = [face(k - 1), face(k)].map(|n| n.normalize_or_zero());
            m.dot(n) > 0.64
        };
        let count = profile.len() - 1;
        let mut along = 0.0;
        let row = |b: &mut Self, k: usize, n: Vec2, along: f32| {
            let n = n.normalize_or(Vec2::X);
            let n = f.n * n.x + f.up * n.y;
            [u0, u1].map(|u| {
                let uv = Vec2::new(u, along);
                b.vertex(at(u, profile[k]), n, f.r.extend(1.0), uv, s.color)
            })
        };
        let mut last = row(self, 0, face(0), along);
        for k in 0..count {
            along += profile[k].distance(profile[k + 1]);
            let round = k + 1 < count && curved(k + 1);
            let bend = if round { face(k + 1) } else { Vec2::ZERO };
            let next = row(self, k + 1, face(k) + bend, along);
            let ([i, j], [m, l]) = (last, next);
            self.indices(s.mat, &[i, j, l, i, l, m]);
            last = if round || k + 1 == count {
                next
            } else {
                row(self, k + 1, face(k + 1), along)
            };
        }
        if !capped {
            return;
        }
        for (u, n) in [(u0, -f.r), (u1, f.r)] {
            let corners: Vec<u32> = profile
                .iter()
                .map(|p| self.vertex(at(u, *p), n, f.up.extend(1.0), *p, s.color))
                .collect();
            for k in 1..count {
                let [a, b, c] = [corners[0], corners[k], corners[k + 1]];
                let t = if u == u0 { [a, b, c] } else { [c, b, a] };
                self.indices(s.mat, &t);
            }
        }
    }

    /// Box without a bottom, whose upright and top edges are cut off by `r`.
    pub fn block(
        &mut self,
        s: impl Into<Skin>,
        f: &Frame,
        u: [f32; 2],
        v: [f32; 2],
        d: [f32; 2],
        r: f32,
    ) {
        let s = s.into();
        let ring = |inset: f32, v: f32| -> [Vec3; 8] {
            let ([u0, u1], [d0, d1]) = ([u[0] + inset, u[1] - inset], [d[0] + inset, d[1] - inset]);
            [
                (u0 + r, d1),
                (u0, d1 - r),
                (u0, d0 + r),
                (u0 + r, d0),
                (u1 - r, d0),
                (u1, d0 + r),
                (u1, d1 - r),
                (u1 - r, d1),
            ]
            .map(|(u, d)| f.at(u, v, d))
        };
        let (foot, rim, top) = (ring(0.0, v[0]), ring(0.0, v[1] - r), ring(r, v[1]));
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.quad(s, [foot[j], foot[i], rim[i], rim[j]]);
            self.quad(s, [rim[j], rim[i], top[i], top[j]]);
        }
        for i in 1..7 {
            self.tri(s, [top[0], top[i + 1], top[i]]);
        }
    }

    /// Axis-aligned box.
    pub fn cuboid(&mut self, s: impl Into<Skin>, min: Vec3, max: Vec3) {
        let f = Frame::wall(min.with_z(0.0), Vec3::new(max.x, min.y, 0.0));
        let size = max - min;
        self.bar(s, &f, 0.0, size.x, min.z, max.z, -size.y, 0.0, 0);
    }

    /// Tapered tube with smooth sides.  `caps` closes the ends.
    #[allow(clippy::too_many_arguments)]
    pub fn tube(
        &mut self,
        s: impl Into<Skin>,
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        sides: u32,
        caps: bool,
    ) {
        let s = s.into();
        let axis = (b - a).normalize_or(Vec3::Z);
        let (x, y) = axis.any_orthonormal_pair();
        let len = a.distance(b);
        let slope = (ra - rb) / len.max(1e-6);
        let base = self.positions.len() as u32;
        for i in 0..=sides {
            let t = i as f32 / sides as f32;
            let (sin, cos) = (t * TAU).sin_cos();
            let d = x * cos + y * sin;
            let n = (d + axis * slope).normalize();
            let tan = (y * cos - x * sin).extend(1.0);
            let arc = t * TAU * ra.max(rb);
            self.vertex(a + d * ra, n, tan, Vec2::new(arc, 0.0), s.color);
            self.vertex(b + d * rb, n, tan, Vec2::new(arc, len), s.color);
        }
        let mut idx = Vec::with_capacity(sides as usize * 6);
        for i in 0..sides {
            let q = base + i * 2;
            idx.extend([q, q + 2, q + 3, q, q + 3, q + 1]);
        }
        self.indices(s.mat, &idx);
        if caps {
            for (c, r, n) in [(a, ra, -axis), (b, rb, axis)] {
                if r > 0.0 {
                    self.disc(s, c, n, r, sides);
                }
            }
        }
    }

    /// Flat disc facing `n`.
    pub fn disc(&mut self, s: impl Into<Skin>, c: Vec3, n: Vec3, r: f32, sides: u32) {
        let s = s.into();
        let (x, y) = n.any_orthonormal_pair();
        let t = x.extend(1.0);
        let base = self.vertex(c, n, t, Vec2::ZERO, s.color);
        for i in 0..sides {
            let (sin, cos) = (i as f32 / sides as f32 * TAU).sin_cos();
            self.vertex(
                c + (x * cos + y * sin) * r,
                n,
                t,
                Vec2::new(cos, sin) * r,
                s.color,
            );
        }
        let idx: Vec<u32> = (0..sides)
            .flat_map(|i| [base, base + 1 + i, base + 1 + (i + 1) % sides])
            .collect();
        self.indices(s.mat, &idx);
    }

    /// Tube through `path`, with mitered joints.
    pub fn pipe(&mut self, s: impl Into<Skin>, path: &[Vec3], r: f32, sides: u32) {
        let s = s.into();
        if path.len() < 2 {
            return;
        }
        let dir = |i: usize| {
            let a = path[i.saturating_sub(1)];
            let b = path[(i + 1).min(path.len() - 1)];
            (b - a).normalize_or(Vec3::Z)
        };
        let mut x = dir(0).any_orthonormal_vector();
        let base = self.positions.len() as u32;
        let mut along = 0.0;
        for i in 0..path.len() {
            let axis = dir(i);
            x = (x - axis * x.dot(axis)).normalize_or(axis.any_orthonormal_vector());
            let y = axis.cross(x);
            if i > 0 {
                along += path[i].distance(path[i - 1]);
            }
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * TAU;
                let (sin, cos) = a.sin_cos();
                let n = x * cos + y * sin;
                let t = (y * cos - x * sin).extend(1.0);
                self.vertex(path[i] + n * r, n, t, Vec2::new(a * r, along), s.color);
            }
        }
        let ring = sides + 1;
        let mut idx = Vec::new();
        for i in 0..path.len() as u32 - 1 {
            for k in 0..sides {
                let q = base + i * ring + k;
                idx.extend([q, q + 1, q + ring + 1, q, q + ring + 1, q + ring]);
            }
        }
        self.indices(s.mat, &idx);
        self.disc(s, path[0], -dir(0), r, sides);
        self.disc(s, path[path.len() - 1], dir(path.len() - 1), r, sides);
    }

    /// Surface of revolution about the vertical through `c`.  `profile` lists
    /// `(radius, height)` from the bottom up.
    pub fn lathe(&mut self, s: impl Into<Skin>, c: Vec3, profile: &[(f32, f32)], sides: u32) {
        let s = s.into();
        let base = self.positions.len() as u32;
        let mut along = 0.0;
        for (i, &(r, z)) in profile.iter().enumerate() {
            let (a, b) = (
                profile[i.saturating_sub(1)],
                profile[(i + 1).min(profile.len() - 1)],
            );
            let slope = Vec2::new(b.1 - a.1, a.0 - b.0).normalize_or(Vec2::X);
            if i > 0 {
                along += Vec2::new(r - a.0, z - a.1).length();
            }
            for k in 0..=sides {
                let t = k as f32 / sides as f32 * TAU;
                let (sin, cos) = t.sin_cos();
                let n = Vec3::new(cos * slope.x, sin * slope.x, slope.y);
                let tan = Vec3::new(-sin, cos, 0.0).extend(1.0);
                let p = c + Vec3::new(cos * r, sin * r, z);
                self.vertex(p, n, tan, Vec2::new(t * r, along), s.color);
            }
        }
        let ring = sides + 1;
        let mut idx = Vec::new();
        for i in 0..profile.len() as u32 - 1 {
            for k in 0..sides {
                let q = base + i * ring + k;
                idx.extend([q, q + 1, q + ring + 1, q, q + ring + 1, q + ring]);
            }
        }
        self.indices(s.mat, &idx);
    }

    pub fn sphere(&mut self, s: impl Into<Skin>, c: Vec3, r: f32, sides: u32) {
        let n = (sides / 2).max(3);
        let profile: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let (sin, cos) = (i as f32 / n as f32 * PI).sin_cos();
                (sin * r, -cos * r)
            })
            .collect();
        self.lathe(s, c, &profile, sides);
    }

    /// Moves the UVs of every vertex since `mark`.
    pub fn map_uvs(&mut self, mark: usize, f: impl Fn(Vec2) -> Vec2) {
        for uv in &mut self.uvs[mark..] {
            *uv = f(*uv);
        }
    }

    /// Flat polygon at height `z`, facing up or down.  UVs are the plan
    /// position.
    pub fn floor(&mut self, s: impl Into<Skin>, poly: &Polygon, z: f32, up: bool) {
        self.sloped(s, poly, |_| z, up);
    }

    /// Polygon draped over a plane or a gentle surface.
    pub fn sloped(
        &mut self,
        s: impl Into<Skin>,
        poly: &Polygon,
        z: impl Fn(Vec2) -> f32,
        up: bool,
    ) {
        let s = s.into();
        let (pts, idx) = triangulate(poly);
        let e = 0.05;
        let base = self.positions.len() as u32;
        for &p in &pts {
            let h = z(p);
            let (dx, dy) = (z(p + Vec2::X * e) - h, z(p + Vec2::Y * e) - h);
            let mut n = Vec3::new(-dx / e, -dy / e, 1.0).normalize();
            if !up {
                n = -n;
            }
            let t = Vec3::X.extend(if up { 1.0 } else { -1.0 });
            self.vertex(p.extend(h), n, t, p, s.color);
        }
        let tris: Vec<u32> = idx
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[a, b, c]| if up { [a, b, c] } else { [a, c, b] })
            .map(|i| i + base)
            .collect();
        self.indices(s.mat, &tris);
    }

    /// Vertical band around a ring, facing right of travel: outward for a
    /// counterclockwise ring.
    pub fn band(&mut self, s: impl Into<Skin>, ring: &[Vec2], z0: f32, z1: f32) {
        let s = s.into();
        let mut u = 0.0;
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let f = Frame::wall(a.extend(0.0), b.extend(0.0));
            let w = a.distance(b);
            self.rect_uv(
                s,
                &f,
                [0.0, w, z0, z1],
                0.0,
                [Vec2::new(u, z0), Vec2::new(u + w, z1)],
            );
            u += w;
        }
    }

    /// Solid slab between two heights.
    pub fn slab(&mut self, s: impl Into<Skin>, poly: &Polygon, z0: f32, z1: f32) {
        let s = s.into();
        self.floor(s, poly, z1, true);
        self.floor(s, poly, z0, false);
        self.band(s, &ring(&poly.outer), z0, z1);
        for h in &poly.holes {
            self.band(s, &ring(h), z0, z1);
        }
    }

    /// Number of vertices so far, for [`Builder::raise`].
    pub fn mark(&self) -> usize {
        self.positions.len()
    }

    /// Lifts each vertex added since `mark` by the height at that place.
    pub fn raise(&mut self, mark: usize, height: impl Fn(Vec2) -> f32) {
        for p in &mut self.positions[mark..] {
            p.z += height(p.truncate());
        }
    }

    /// Appends another builder's triangles, transformed by a rigid motion or
    /// a uniform scale.
    pub fn merge(&mut self, o: &Builder, m: Affine3A) {
        let base = self.positions.len() as u32;
        self.positions
            .extend(o.positions.iter().map(|&p| m.transform_point3(p)));
        let turn = |v: Vec3| m.transform_vector3(v).normalize_or_zero();
        self.normals.extend(o.normals.iter().map(|&n| turn(n)));
        self.tangents
            .extend(o.tangents.iter().map(|t| turn(t.truncate()).extend(t.w)));
        self.uvs.extend_from_slice(&o.uvs);
        self.colors.extend_from_slice(&o.colors);
        self.occlusion.extend_from_slice(&o.occlusion);
        for (mat, idx) in &o.groups {
            let shifted: Vec<u32> = idx.iter().map(|i| i + base).collect();
            self.indices(*mat, &shifted);
        }
    }
}

pub fn ring(r: &[[f32; 2]]) -> Vec<Vec2> {
    r.iter().map(|&p| p.into()).collect()
}

pub fn polygon(outer: &[Vec2]) -> Polygon {
    Polygon {
        outer: outer.iter().map(|p| p.to_array()).collect(),
        holes: Vec::new(),
    }
}

/// The polygon moved by `-origin`, for tile-local work.
pub fn local(p: &Polygon, origin: DVec3) -> Polygon {
    let shift = |r: &Vec<[f32; 2]>| {
        r.iter()
            .map(|q| {
                [
                    (q[0] as f64 - origin.x) as f32,
                    (q[1] as f64 - origin.y) as f32,
                ]
            })
            .collect()
    };
    Polygon {
        outer: shift(&p.outer),
        holes: p.holes.iter().map(shift).collect(),
    }
}

/// Vertices and counterclockwise triangles.
pub fn triangulate(poly: &Polygon) -> (Vec<Vec2>, Vec<u32>) {
    let mut pts = ring(&poly.outer);
    let mut holes = Vec::new();
    for h in &poly.holes {
        holes.push(pts.len() as u32);
        pts.extend(ring(h));
    }
    let mut idx = Vec::new();
    earcut::Earcut::new().earcut(pts.iter().map(|p| p.to_array()), &holes, &mut idx);
    for t in idx.as_chunks_mut::<3>().0 {
        let [a, b, c] = t.map(|i: u32| pts[i as usize]);
        if (b - a).perp_dot(c - a) < 0.0 {
            t.swap(1, 2);
        }
    }
    (pts, idx)
}

pub fn area(r: &[Vec2]) -> f32 {
    (0..r.len())
        .map(|i| r[i].perp_dot(r[(i + 1) % r.len()]))
        .sum::<f32>()
        / 2.0
}

pub fn centroid(r: &[Vec2]) -> Vec2 {
    let o = r[0];
    let (mut c, mut a) = (Vec2::ZERO, 0.0);
    for i in 0..r.len() {
        let (p, q) = (r[i] - o, r[(i + 1) % r.len()] - o);
        let w = p.perp_dot(q);
        c += (p + q) * w;
        a += w;
    }
    if a.abs() < 1e-6 { o } else { o + c / (3.0 * a) }
}

pub fn contains(r: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut j = r.len() - 1;
    for i in 0..r.len() {
        let (a, b) = (r[i], r[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Distance from `p` to a segment, and the fraction along the segment.
pub fn segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (p.distance(a + d * t), t)
}

/// Distance to a ring's edges.
pub fn edge_distance(r: &[Vec2], p: Vec2) -> f32 {
    (0..r.len())
        .map(|i| segment(p, r[i], r[(i + 1) % r.len()]).0)
        .fold(f32::MAX, f32::min)
}

/// Drops duplicate and nearly collinear points.
pub fn tidy(r: &[Vec2], tolerance: f32) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = r.to_vec();
    out.dedup_by(|a, b| a.distance(*b) < 0.05);
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        if segment(b, a, c).0 < tolerance {
            out.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    out
}

/// Moves every edge of a counterclockwise ring inward by `d` (outward when
/// negative), mitering corners.
pub fn inset(r: &[Vec2], d: f32) -> Vec<Vec2> {
    let n = r.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
            let e0 = (b - a).normalize_or(Vec2::X);
            let e1 = (c - b).normalize_or(e0);
            let (n0, n1) = (e0.perp(), e1.perp());
            let m = (n0 + n1).normalize_or(n0);
            b + m * (d / m.dot(n0).max(0.35))
        })
        .collect()
}

/// Smallest-area rectangle around a ring: center, unit axis of the long side,
/// and half sizes along and across the axis.
pub fn bounding_box(r: &[Vec2]) -> (Vec2, Vec2, Vec2) {
    let mut best = (f32::MAX, Vec2::ZERO, Vec2::X, Vec2::ZERO);
    for i in 0..r.len() {
        let Some(x) = (r[(i + 1) % r.len()] - r[i]).try_normalize() else {
            continue;
        };
        let y = x.perp();
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for p in r {
            let q = Vec2::new(p.dot(x), p.dot(y));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let s = hi - lo;
        if s.x * s.y < best.0 * 0.999 {
            let c = (lo + hi) / 2.0;
            best = (s.x * s.y, x * c.x + y * c.y, x, s / 2.0);
        }
    }
    let (_, c, x, h) = best;
    if h.x >= h.y {
        (c, x, h)
    } else {
        (c, x.perp(), Vec2::new(h.y, h.x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l_shape() -> Vec<Vec2> {
        [(0., 0.), (10., 0.), (10., 4.), (4., 4.), (4., 9.), (0., 9.)]
            .map(Vec2::from)
            .to_vec()
    }

    #[test]
    fn a_base_course_stands_on_the_ground() {
        let c = Cladding {
            joints: Joints::Stucco,
            foot: 0.3,
            painted: false,
        };
        let foot = |s: Skin| (s.color[3] - CLAD) >> 3;
        let wall = Skin::from(Surface::Stucco);
        assert_eq!(foot(wall.clad(c, 0.0)), 1);
        assert_eq!(foot(wall.clad(c, 1.0)), 4);
        assert_eq!(foot(wall.clad(c, 1.0).unjointed()), 4);
        assert_eq!(wall.unjointed(), wall);
    }

    #[test]
    fn walls_of_a_footprint_face_outward() {
        let r = l_shape();
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let f = Frame::wall(a.extend(0.0), b.extend(0.0));
            let out = f.at(a.distance(b) / 2.0, 0.0, 0.1).truncate();
            assert!(!contains(&r, out));
        }
    }

    #[test]
    fn bars_wind_toward_their_normals() {
        let mut b = Builder::new();
        let f = Frame::facing(Vec3::new(3.0, 1.0, 0.0), 0.7);
        b.bar(Surface::Asphalt, &f, 0.0, 2.0, 0.0, 1.0, -0.5, 0.5, 0);
        b.tube(Surface::Asphalt, Vec3::ZERO, Vec3::Z, 0.3, 0.2, 8, true);
        b.sphere(Surface::Asphalt, Vec3::ZERO, 1.0, 12);
        b.pipe(Surface::Asphalt, &[Vec3::ZERO, Vec3::X, Vec3::ONE], 0.1, 6);
        let steps = [
            (0.0, 0.0),
            (0.1, 0.0),
            (0.12, 0.05),
            (0.12, 0.1),
            (0.0, 0.1),
        ];
        b.sweep(
            Surface::Asphalt,
            &f,
            [0.0, 2.0],
            &steps.map(Vec2::from),
            true,
        );
        b.block(
            Surface::Asphalt,
            &f,
            [0.0, 2.0],
            [0.0, 1.0],
            [-0.5, 0.5],
            0.05,
        );
        let m = b.finish();
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let g = (b - a).cross(c - a);
            let n = m.normals[t[0] as usize] + m.normals[t[1] as usize] + m.normals[t[2] as usize];
            assert!(g.length() < 1e-6 || g.dot(n) > 0.0, "{a} {b} {c}");
        }
    }

    #[test]
    fn insetting_shrinks_and_tidying_drops_collinear_points() {
        let r = l_shape();
        assert!((area(&r) - area(&inset(&r, 0.5))) > 10.0);
        let mut bumpy = r.clone();
        bumpy.insert(1, Vec2::new(5.0, 0.01));
        assert_eq!(tidy(&bumpy, 0.05).len(), r.len());
    }

    #[test]
    fn bounding_box_follows_a_turned_rectangle() {
        let t = Vec2::from_angle(0.5);
        let r = [(0., 0.), (8., 0.), (8., 3.), (0., 3.)].map(|p| t.rotate(Vec2::from(p)));
        let (_, axis, half) = bounding_box(&r);
        assert!(axis.dot(t).abs() > 0.999 && (half - Vec2::new(4.0, 1.5)).length() < 1e-3);
    }
}
