//! Rails, ties, and flangeways, on the track bed that the ground provides.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{RailEdge, RailKind};
use rtd_render::{Image, MaterialId, MeshData};
use rtd_world::surface::{Ground, SurfaceBuilder};

use crate::chunks::Chunks;
use crate::drape::Drape;
use crate::noise::unit;
use crate::paint::GroundMaterials;

/// Center of each rail head from the track's center.
const RAIL: f32 = 0.753;
const HEAD: f32 = 0.035;
/// Ground this close below the rail heads belongs to embedded track.
const EMBEDDED: f32 = 0.1;
const TIE_TOP: f32 = 0.172;
/// Width of the slope of ballast around a tie.
const BANK: f32 = 0.12;

/// Ties per repeat of [`ties_image`].
const TIES: f32 = 4.0;
/// From the track's center to the edge of the picture.
const PICTURE: f32 = 1.45;
/// The picture lies this far above the ties.
const ABOVE: f32 = 0.004;
/// Average color of the ballast's texture.
const BALLAST: u32 = 0x726c66;
const POLISHED: u32 = 0xc2c0bc;

/// Spacing, half of the length, and half of the width of ties.
fn sizes(wood: bool) -> (f32, f32, f32) {
    if wood {
        (0.50, 1.30, 0.115)
    } else {
        (0.75, 1.30, 0.13)
    }
}

/// Half of a 115 lb rail, from the top of the head down to the foot.
const SIDE: [(f32, f32); 6] = [
    (0.035, -0.006),
    (0.034, -0.036),
    (0.009, -0.050),
    (0.009, -0.140),
    (0.069, -0.156),
    (0.069, -0.166),
];

struct Line {
    p: Vec<Vec2>,
    z: Vec<f32>,
    /// Heights of the left and the right rail.
    heads: Vec<[f32; 2]>,
    /// Unit left normals.
    n: Vec<Vec2>,
    kind: RailKind,
    /// The part of the sheet that holds the track.
    part: u32,
}

impl Line {
    fn new(e: &RailEdge, origin: DVec2, part: u32) -> Self {
        let mut p: Vec<DVec2> = Vec::new();
        let mut z = Vec::new();
        for q in &e.points {
            let v = DVec2::new(q[0] as f64, q[1] as f64) - origin;
            if p.last().is_none_or(|l: &DVec2| l.distance(v) > 0.05) {
                p.push(v);
                z.push(q[2]);
            }
        }
        let n = rtd_world::surface::ribbon::normals(&p);
        Self {
            p: p.iter().map(|v| v.as_vec2()).collect(),
            n: n.iter().map(|v| v.as_vec2()).collect(),
            heads: vec![],
            z,
            kind: e.kind,
            part,
        }
    }

    fn open(&self, drape: &Drape, i: usize, t: f32) -> bool {
        let q = self.p[i - 1].lerp(self.p[i], t) + self.n[i] * 0.3;
        let z = self.z[i - 1] + (self.z[i] - self.z[i - 1]) * t;
        drape.ground(q).is_none_or(|(g, _)| z - g > EMBEDDED)
    }

    /// Adds points where the track enters and leaves pavement, and lays the
    /// rails on the pavement in between.
    fn split(&mut self, drape: &Drape) {
        const STEP: f32 = 0.4;
        /// Between a rail and the pavement around, where tracks at two heights
        /// share a slab.
        const APART: f32 = 0.15;
        let mut i = 1;
        while i < self.p.len() {
            let (a, b) = (self.p[i - 1], self.p[i]);
            let n = (a.distance(b) / STEP).ceil() as usize;
            if n > 1 && inside((a + b) / 2.0) {
                let at = |k: usize| (k as f32 + 0.5) / n as f32;
                let first = self.open(drape, i, at(0));
                let change = (1..n).find(|&k| self.open(drape, i, at(k)) != first);
                let end = change.unwrap_or(n);
                let end = if first { end } else { end.min(4) };
                if end < n {
                    let t = end as f32 / n as f32;
                    self.p.insert(i, a.lerp(b, t));
                    self.z
                        .insert(i, self.z[i - 1] + (self.z[i] - self.z[i - 1]) * t);
                    let normal = self.n[i - 1].lerp(self.n[i], t).normalize_or(self.n[i]);
                    self.n.insert(i, normal);
                }
            }
            i += 1;
        }
        self.heads = self.z.iter().map(|&z| [z; 2]).collect();
        let paved: Vec<bool> = (1..self.p.len())
            .map(|i| inside((self.p[i - 1] + self.p[i]) / 2.0) && !self.open(drape, i, 0.5))
            .collect();
        for (i, heads) in self.heads.iter_mut().enumerate() {
            if paved.get(i) == Some(&true) || i > 0 && paved[i - 1] {
                for (head, side) in heads.iter_mut().zip([RAIL, -RAIL]) {
                    if let Some((g, _)) = drape.ground(self.p[i] + self.n[i] * side)
                        && (g - *head).abs() < APART
                    {
                        *head = g;
                    }
                }
            }
        }
    }

    /// Signed distance to the left of the track, when `q` lies beside it.
    fn beside(&self, q: Vec2) -> Option<f32> {
        let mut best: Option<f32> = None;
        for w in self.p.windows(2) {
            let d = w[1] - w[0];
            let t = (q - w[0]).dot(d) / d.length_squared();
            if (-0.05..=1.05).contains(&t) {
                let s = d.perp_dot(q - w[0]) / d.length();
                if best.is_none_or(|b| s.abs() < b.abs()) {
                    best = Some(s);
                }
            }
        }
        best
    }
}

fn inside(p: Vec2) -> bool {
    p.cmpge(Vec2::ZERO).all() && p.cmplt(Vec2::splat(512.0)).all()
}

fn quad(out: &mut MeshData, m: MaterialId, p: [Vec3; 4], n: [Vec3; 4], uv: [Vec2; 4]) {
    let i = [0, 1, 2, 3].map(|k| out.vertex(p[k], n[k], uv[k]));
    out.triangles(m, &[i[0], i[1], i[2], i[0], i[2], i[3]]);
}

/// Adds the tracks inside the tile to `chunks`.
pub fn build(
    chunks: &mut Chunks,
    b: &SurfaceBuilder,
    drapes: &[(u32, Drape)],
    origin: DVec2,
    m: &GroundMaterials,
) {
    let mut lines: Vec<Line> = b
        .rails_within(origin - 8.0, origin + 520.0)
        .into_iter()
        .map(|r| Line::new(&b.rails.edges[r.ix()], origin, b.rail_part(r)))
        .filter(|l| l.p.len() > 1)
        .collect();
    for l in &mut lines {
        if let Some((_, drape)) = drapes.iter().find(|d| d.0 == l.part) {
            l.split(drape);
        }
    }
    for (k, l) in lines.iter().enumerate() {
        let Some((_, drape)) = drapes.iter().find(|d| d.0 == l.part) else {
            continue;
        };
        let mut s = 0.0;
        for i in 1..l.p.len() {
            let (a, c) = (l.p[i - 1], l.p[i]);
            let len = a.distance(c);
            let mid = (a + c) / 2.0;
            if inside(mid) {
                let open = l.open(drape, i, 0.5);
                rails(chunks, l, i, s, open, m);
                if open {
                    picture(chunks, l, i, s, m);
                    ties(chunks, &lines, k, i, s, drape, m);
                }
            }
            s += len;
        }
    }
}

fn rails(chunks: &mut Chunks, l: &Line, i: usize, s: f32, open: bool, m: &GroundMaterials) {
    let len = l.p[i - 1].distance(l.p[i]);
    let mid = (l.p[i - 1] + l.p[i]) / 2.0;
    let across = |k: usize, o: f32, up: f32| (l.n[k] * o).extend(up).normalize();
    let (head, side_mat) = if open {
        (m.rail_head, m.rail_side)
    } else {
        (m.rail_inlay, m.rubber)
    };
    for (side, rail) in [RAIL, -RAIL].into_iter().enumerate() {
        let at = |k: usize, o: f32, dz: f32| (l.p[k] + l.n[k] * o).extend(l.heads[k][side] + dz);
        // Slightly proud of the slab where the track is embedded.
        let lift = if open { 0.0 } else { 0.007 };
        // Traffic polishes the running band; the rest of the head stays dull.
        let top = |out: &mut MeshData, half: f32| {
            let (a, b) = (rail + half, rail - half);
            quad(
                out,
                head,
                [
                    at(i - 1, b, lift),
                    at(i, b, lift),
                    at(i, a, lift),
                    at(i - 1, a, lift),
                ],
                [Vec3::Z; 4],
                [
                    Vec2::new(s, 0.0),
                    Vec2::new(s + len, 0.0),
                    Vec2::new(s + len, 2.0 * half),
                    Vec2::new(s, 2.0 * half),
                ],
            );
        };
        chunks.all(mid, |out, level| {
            top(out, if level == 2 { HEAD * 1.6 } else { HEAD * 0.86 });
            let steps: &[usize] = match (open, level) {
                (true, 0) => &[0, 1, 2, 3, 4, 5],
                (true, 1) => &[0, 5],
                _ => &[],
            };
            for side in [1.0f32, -1.0] {
                let mut prev = (HEAD * 0.86, 0.0);
                for &k in steps {
                    let (x, z) = SIDE[k];
                    let (dx, dz) = (x - prev.0, z - prev.1);
                    // Outward normal of the face between two profile points.
                    let normal = (-dz, dx);
                    let p = [
                        at(i, rail + side * prev.0, prev.1),
                        at(i - 1, rail + side * prev.0, prev.1),
                        at(i - 1, rail + side * x, z),
                        at(i, rail + side * x, z),
                    ];
                    let n =
                        [i, i - 1, i - 1, i].map(|k| across(k, side * normal.0, normal.1.max(0.0)));
                    let uv = [
                        Vec2::new(s + len, 0.0),
                        Vec2::new(s, 0.0),
                        Vec2::new(s, dx.hypot(dz)),
                        Vec2::new(s + len, dx.hypot(dz)),
                    ];
                    if side > 0.0 {
                        quad(out, side_mat, p, n, uv);
                    } else {
                        let r = |a: [Vec3; 4]| [a[1], a[0], a[3], a[2]];
                        quad(out, side_mat, r(p), r(n), [uv[1], uv[0], uv[3], uv[2]]);
                    }
                    prev = (x, z);
                }
            }
            if !open && level < 2 {
                // Flangeway on the gauge side, and the rubber boot outside.
                let inner = -rail.signum();
                for (a, b) in [
                    (inner * 0.034, inner * 0.098),
                    (-inner * 0.034, -inner * 0.052),
                ] {
                    let (lo, hi) = (rail + a.min(b), rail + a.max(b));
                    quad(
                        out,
                        m.sealant,
                        [
                            at(i - 1, lo, 0.005),
                            at(i, lo, 0.005),
                            at(i, hi, 0.005),
                            at(i - 1, hi, 0.005),
                        ],
                        [Vec3::Z; 4],
                        [Vec2::ZERO; 4],
                    );
                }
            }
        });
    }
}

/// A track from above, across [`PICTURE`] to each side, and [`TIES`] ties up.
pub fn ties_image(wood: bool, color: u32) -> Image {
    const SIZE: u32 = 256;
    let (pitch, half, wide) = sizes(wood);
    let rgb = |c: u32, k: f32| [16, 8, 0].map(|b| ((c >> b & 255) as f32 * k) as u8);
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        let v = (y as f32 + 0.5) / SIZE as f32 * TIES;
        let shade = 0.83 + 0.12 * unit(v.round() as i64 % TIES as i64, 0, 21);
        for x in 0..SIZE {
            let across = ((x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0).abs() * PICTURE;
            let tie = across < half && (v - v.round()).abs() * pitch < wide;
            let edge = ((PICTURE - across) / (PICTURE - half)).clamp(0.0, 1.0);
            // Decals show through low things in the distance, such as rails.
            rgba.extend(if (across - RAIL).abs() < HEAD {
                rgb(POLISHED, 1.0)
            } else if tie {
                rgb(color, shade)
            } else {
                rgb(BALLAST, 1.0)
            });
            rgba.push((edge * 255.0) as u8);
        }
    }
    Image {
        width: SIZE,
        height: SIZE,
        rgba,
    }
}

/// Lays the picture of the track over one segment, for wherever the ties are
/// too small on screen to draw one by one.
fn picture(chunks: &mut Chunks, l: &Line, i: usize, s: f32, m: &GroundMaterials) {
    let wood = l.kind == RailKind::Freight;
    let repeat = sizes(wood).0 * TIES;
    let material = if wood { m.wood_ties } else { m.ties };
    let end = s + l.p[i - 1].distance(l.p[i]);
    let at = |k: usize, o: f32| (l.p[k] + l.n[k] * o).extend(l.z[k] - TIE_TOP + ABOVE);
    chunks.all((l.p[i - 1] + l.p[i]) / 2.0, |out, _| {
        quad(
            out,
            material,
            [
                at(i - 1, -PICTURE),
                at(i, -PICTURE),
                at(i, PICTURE),
                at(i - 1, PICTURE),
            ],
            [Vec3::Z; 4],
            [
                Vec2::new(0.0, s / repeat),
                Vec2::new(0.0, end / repeat),
                Vec2::new(1.0, end / repeat),
                Vec2::new(1.0, s / repeat),
            ],
        );
    });
}

/// Ties centered within one segment of a track, at even spacing.
fn ties(
    chunks: &mut Chunks,
    lines: &[Line],
    k: usize,
    i: usize,
    s: f32,
    drape: &Drape,
    m: &GroundMaterials,
) {
    let l = &lines[k];
    let wood = l.kind == RailKind::Freight;
    let (pitch, half, wide) = sizes(wood);
    let material = if wood { m.wood_tie } else { m.tie };
    let (a, b) = (l.p[i - 1], l.p[i]);
    let len = a.distance(b);
    let dir = (b - a) / len;
    let mut j = (s / pitch).ceil();
    while j * pitch < s + len {
        let t = (j * pitch - s) / len;
        j += 1.0;
        let c = a.lerp(b, t);
        let n = l.n[i - 1].lerp(l.n[i], t).normalize_or(dir.perp());
        let z = l.z[i - 1] + (l.z[i] - l.z[i - 1]) * t - TIE_TOP;
        // One long tie carries both tracks at a switch.
        let (mut lo, mut hi) = (-half, half);
        let mut taken = false;
        for (o, other) in lines.iter().enumerate() {
            if o == k || other.part != l.part {
                continue;
            }
            if let Some(d) = other.beside(c)
                && d.abs() < 2.45
            {
                if o < k {
                    taken = true;
                    break;
                }
                let toward = -d * (other_heading(other, c).dot(dir)).signum();
                lo = lo.min(toward - half);
                hi = hi.max(toward + half);
            }
        }
        if taken
            || drape
                .ground(c)
                .is_some_and(|g| z + TIE_TOP - g.0 < EMBEDDED)
        {
            continue;
        }
        let (i, j) = ((c.x * 8.0) as i64, (c.y * 8.0) as i64);
        let shade = 0.78 + 0.22 * unit(i, j, 21);
        let jog = (unit(i, j, 22) - 0.5) * if wood { 0.10 } else { 0.02 };
        let color = [(shade * 255.0) as u8; 3];
        let along = (-n.perp()) * wide;
        let p = |x: f32, y: f32, dz: f32| (c + n * (x + jog) + along * y).extend(z + dz);
        chunks.near(c, |out, level| {
            let start = out.positions.len();
            // Concrete ties dip between the rails.
            let top = [
                p(lo, -1.0, 0.0),
                p(lo, 1.0, 0.0),
                p(hi, 1.0, 0.0),
                p(hi, -1.0, 0.0),
            ];
            let up = Vec3::Z;
            quad(out, material, top, [up; 4], [Vec2::ZERO; 4]);
            out.paint(start, [color[0], color[1], color[2], 255]);
            if level == 0 {
                // Bare sides would catch the light of low lamps, and shine as
                // white stripes at night.
                let y = 1.0 + BANK / wide;
                let foot = [
                    p(lo - BANK, -y, -0.05),
                    p(lo - BANK, y, -0.05),
                    p(hi + BANK, y, -0.05),
                    p(hi + BANK, -y, -0.05),
                ];
                for (a, b) in [(1, 2), (3, 0), (0, 1), (2, 3)] {
                    let q = [top[b], top[a], foot[a], foot[b]];
                    quad(out, m.ballast, q, [up; 4], [Vec2::ZERO; 4]);
                }
            }
        });
    }
}

fn other_heading(l: &Line, q: Vec2) -> Vec2 {
    let mut best = (f32::MAX, Vec2::X);
    for w in l.p.windows(2) {
        let d = w[1] - w[0];
        let t = ((q - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        let far = q.distance_squared(w[0] + d * t);
        if far < best.0 {
            best = (far, d.normalize_or(Vec2::X));
        }
    }
    best.1
}

/// Ground that a track lies in.
pub fn bed(g: Ground) -> bool {
    matches!(g, Ground::Ballast | Ground::TrackSlab)
}
