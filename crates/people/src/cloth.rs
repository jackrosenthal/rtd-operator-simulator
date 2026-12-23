//! Cuts, fits, and drapes garments from a [`Cage`].

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::MaterialId;
use rustc_hash::FxHashMap;

use crate::bones::{Bone, Side, Skeleton};
use crate::cage::{Cage, Coord};
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{bump, noise, smoothstep};

type Field<'a> = Box<dyn Fn(&Coord) -> f32 + 'a>;
type Tint<'a> = Box<dyn Fn(&Coord) -> [u8; 3] + 'a>;

/// How to make one garment.
pub(crate) struct Cut<'a> {
    /// The garment covers where this is positive; values are about meters
    /// near the edge.
    pub keep: Field<'a>,
    /// Distance from the body in meters.
    pub ease: Field<'a>,
    /// Rounds of smoothing, which bridge hollows.
    pub smooth: u32,
    /// How fast the cloth may fall back toward the body, in meters per meter:
    /// near 0 hangs straight, and 1 or more clings.
    pub cling: f32,
    /// Depth of the folds in meters.
    pub folds: f32,
    /// Thickness at the hems.
    pub hem: f32,
    /// Quilted channels per meter, for down jackets.
    pub quilt: f32,
    pub material: MaterialId,
    pub tint: Tint<'a>,
    pub seed: u32,
    /// Extra length in meters past the ends of the legs and sleeves.
    pub longer: [f32; 2],
    pub skirt: Option<Skirt>,
}

/// Cloth that hangs free of the legs, below a cut across the hips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Skirt {
    /// Height of the cut on the unshaped body, where `keep` ends.
    pub cut: f32,
    pub length: f32,
    /// Meters outward per meter of length.
    pub flare: f32,
    /// Depth of the folds at the hem.
    pub folds: f32,
}

impl<'a> Cut<'a> {
    pub fn new(material: MaterialId, keep: impl Fn(&Coord) -> f32 + 'a) -> Self {
        Self {
            keep: Box::new(keep),
            ease: Box::new(|_| 0.01),
            smooth: 6,
            cling: 0.25,
            folds: 0.006,
            hem: 0.003,
            quilt: 0.0,
            material,
            tint: Box::new(|_| [255; 3]),
            seed: 0,
            longer: [0.0; 2],
            skirt: None,
        }
    }
}

/// A garment's surface before trimming, reused for collars and pockets.
pub(crate) struct Draped {
    pub pos: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    /// Where the mesh holds the surface: a triangle's place among those of
    /// the material, and the cage's vertices.
    pub sewn: Vec<(usize, [u32; 3])>,
    pub material: MaterialId,
}

/// Pushes points outward so that cloth hangs from whatever is above.
struct Hang {
    around: usize,
    down: usize,
    reach: Vec<f32>,
}

impl Hang {
    /// `items` are `(down in meters, around in radians, radius)`.
    fn new(items: impl Iterator<Item = (f32, f32, f32)>, length: f32, cling: f32) -> Self {
        let (around, down) = (36, 48);
        let mut reach = vec![0.0f32; around * down];
        let mut put = |i: usize, a: i32, r: f32| {
            let a = a.rem_euclid(around as i32) as usize;
            reach[i * around + a] = reach[i * around + a].max(r);
        };
        for (d, a, r) in items {
            let i = (d / length * down as f32) as i32;
            if !(0..down as i32).contains(&i) {
                continue;
            }
            let a = (a / TAU * around as f32).round() as i32;
            for k in -1..=1 {
                put(i as usize, a + k, r);
            }
        }
        let step = length / down as f32;
        for i in 1..down {
            for a in 0..around {
                let above = reach[(i - 1) * around + a] - cling * step;
                reach[i * around + a] = reach[i * around + a].max(above);
            }
            // Cloth spans the hollows around the body too.
            let row: Vec<f32> = reach[i * around..(i + 1) * around].to_vec();
            for a in 0..around {
                let (l, r) = (row[(a + around - 2) % around], row[(a + 2) % around]);
                let span = (l + r) * 0.5 * (PI * 4.0 / around as f32).cos();
                reach[i * around + a] = row[a].max(span);
            }
        }
        Self {
            around,
            down,
            reach,
        }
    }

    fn at(&self, d: f32, a: f32) -> f32 {
        let y = (d * self.down as f32 - 0.5).clamp(0.0, self.down as f32 - 1.001);
        let x = (a / TAU * self.around as f32).rem_euclid(self.around as f32);
        let (i, k) = (y as usize, x as usize % self.around);
        let (fy, fx) = (y - i as f32, x.fract());
        let get = |i: usize, k: usize| self.reach[i * self.around + k % self.around];
        let row = |i| get(i, k) * (1.0 - fx) + get(i, k + 1) * fx;
        row(i) * (1.0 - fy) + row(i + 1) * fy
    }
}

impl Cut<'_> {
    pub fn drape(&self, cage: &Cage, body: &[Vec3], sk: &Skeleton) -> Draped {
        let mut p = body.to_vec();
        cage.relax(&mut p, self.smooth);
        let n = cage.normals(&p);
        for (v, c) in cage.coords.iter().enumerate() {
            let mut o = n[v] * (self.ease)(c);
            // Pushed toward the middle, both sides of a hollow would cross.
            if c.arm < 0.05 && o.y * c.base.y < 0.0 {
                o.y *= smoothstep(0.1, 0.4, c.leg);
            }
            p[v] += o;
        }
        self.hang(cage, &mut p, sk);
        for (v, c) in cage.coords.iter().enumerate() {
            if c.leg >= 0.0 && c.side != 0.0 && c.leg < 1.0 {
                p[v].y = (p[v].y * c.side).max(0.002) * c.side;
            }
        }
        let n = cage.normals(&p);
        for (v, c) in cage.coords.iter().enumerate() {
            p[v] += n[v] * (self.crease(c) + self.channel(c));
        }
        let normal = cage.normals(&p);
        Draped {
            pos: p,
            normal,
            sewn: Vec::new(),
            material: self.material,
        }
    }

    fn hang(&self, cage: &Cage, p: &mut [Vec3], sk: &Skeleton) {
        if self.cling >= 1.0 {
            return;
        }
        // The torso, from the shoulder blades to the hips.
        let top = sk.rest[Bone::ClavicleL as usize].z - 0.04;
        let bottom = sk.rest[Bone::ThighL as usize].z - 0.25;
        let axis = sk.rest[Bone::Spine2 as usize];
        let polar = |q: Vec3| {
            let r = Vec2::new(q.x - axis.x, q.y);
            (top - q.z, r.y.atan2(r.x), r.length())
        };
        let on_torso = |c: &Coord| c.arm < 0.05 && c.leg < 0.35;
        let length = top - bottom;
        let hang = Hang::new(
            cage.coords
                .iter()
                .zip(p.iter())
                .filter(|(c, _)| on_torso(c))
                .map(|(_, &q)| polar(q)),
            length,
            self.cling,
        );
        for (c, q) in cage.coords.iter().zip(p.iter_mut()) {
            if !on_torso(c) {
                continue;
            }
            let (d, a, r) = polar(*q);
            if d < 0.0 || r < 1e-4 {
                continue;
            }
            let fade = smoothstep(0.0, 0.08, d) * smoothstep(0.35, 0.1, c.leg);
            let want = r + (hang.at(d / length, a) - r).max(0.0) * fade;
            q.x = axis.x + (q.x - axis.x) * want / r;
            q.y *= want / r;
        }
        for side in Side::BOTH {
            let get = |b: Bone| sk.rest[side.of(b) as usize];
            for (a, b, c, leg) in [
                (Bone::ThighL, Bone::CalfL, Bone::FootL, true),
                (Bone::UpperArmL, Bone::ForearmL, Bone::HandL, false),
            ] {
                let (a, b, c) = (get(a), get(b), get(c));
                let t = |k: &Coord| if leg { k.leg } else { k.arm };
                // Above, the shoulder or the hip would puff the cloth out.
                let first = if leg { 0.1 } else { 0.32 };
                let mine = |k: &Coord| k.side == side.sign() && t(k) > first;
                let total = a.distance(b) + b.distance(c);
                let front = if leg { Vec3::X } else { Vec3::Z };
                let polar = |k: &Coord, q: Vec3| {
                    let s = t(k);
                    let (o, dir) = if s < 1.0 {
                        (a.lerp(b, s), b - a)
                    } else {
                        (b.lerp(c, s - 1.0), c - b)
                    };
                    let dir = dir.normalize();
                    let r = q - o;
                    let r = r - dir * r.dot(dir);
                    let u = (front - dir * front.dot(dir)).normalize();
                    let ang = r.dot(dir.cross(u)).atan2(r.dot(u));
                    (s.min(2.15) / 2.15 * total, ang, r)
                };
                let hang = Hang::new(
                    cage.coords
                        .iter()
                        .zip(p.iter())
                        .filter(|(k, _)| mine(k))
                        .map(|(k, &q)| {
                            let (d, a, r) = polar(k, q);
                            (d, a, r.length())
                        }),
                    total,
                    self.cling * 0.6,
                );
                for (k, q) in cage.coords.iter().zip(p.iter_mut()) {
                    if !mine(k) {
                        continue;
                    }
                    let (d, a, r) = polar(k, *q);
                    let len = r.length().max(1e-4);
                    let more = (hang.at(d / total, a) - len).max(0.0);
                    *q += r / len * more * smoothstep(first, first + 0.25, t(k));
                }
            }
        }
    }

    /// Folds where cloth gathers: elbows, knees, ankles, and below the chest.
    fn crease(&self, c: &Coord) -> f32 {
        if self.folds == 0.0 {
            return 0.0;
        }
        let b = c.base;
        let ridge = |p: Vec3, s: u32| {
            let n = noise(p, self.seed ^ s);
            1.0 - (n.abs() * 2.2).min(1.0) * 1.6
        };
        let mut d = 0.35 * noise(b * 9.0, self.seed);
        if c.side != 0.0 {
            let t = if c.leg > c.arm { c.leg } else { c.arm };
            let twist = c.around.sin() * 0.05 + c.around.cos() * 0.03;
            let p = Vec3::new(t * 9.0 + twist * 40.0, c.around.sin(), c.around.cos());
            let bend = bump(t, 1.0, 0.22);
            let end = if c.leg > c.arm {
                bump(t, 1.95, 0.22)
            } else {
                bump(t, 1.85, 0.25)
            };
            let top = bump(t, 0.12, 0.25) * 0.8;
            d += ridge(p, 1) * (bend + end + top) * 0.9;
            // Long folds down the limb.
            let q = Vec3::new(t * 1.6, c.around.sin() * 1.7, c.around.cos() * 1.7);
            d += ridge(q, 2) * 0.35;
        } else {
            let low = 1.0 - c.torso;
            let q = Vec3::new(c.around.sin() * 3.2, c.around.cos() * 3.2, c.torso * 1.3);
            d += ridge(q, 3) * (0.3 + 0.7 * smoothstep(0.1, 0.8, low));
            // Pulls from the armpits toward the waist.
            let p = Vec3::new(b.y.abs() * 9.0 + b.z * 14.0, b.x * 5.0, b.y.signum());
            d += ridge(p, 4) * 0.5 * bump(c.torso, 0.45, 0.2);
        }
        d * self.folds
    }

    fn channel(&self, c: &Coord) -> f32 {
        if self.quilt == 0.0 {
            return 0.0;
        }
        let t = if c.side == 0.0 {
            c.base.z
        } else {
            0.25 * if c.leg > c.arm { c.leg * 1.6 } else { c.arm }
        };
        let s = (t * self.quilt * PI).sin().abs();
        0.016 * s.sqrt() - 0.008
    }

    /// Trims the draped surface, and adds the result to `mesh`.
    pub fn sew(&self, cage: &Cage, d: &mut Draped, sk: &Skeleton, mesh: &mut Mesh) {
        let mut sewn = Vec::new();
        let base = mesh.count_of(self.material);
        let field: Vec<f32> = cage.coords.iter().map(&self.keep).collect();
        let mut out: Vec<u32> = Vec::new();
        // Corners used whole, and corners cut into edges.
        let mut whole = vec![u32::MAX; cage.corners.len()];
        let mut split = FxHashMap::<(u32, u32), u32>::default();
        // Rim edges as `(mesh vertex, inward direction)` pairs.
        let mut rim: Vec<(u32, u32)> = Vec::new();
        let mut place = FxHashMap::<u32, Coord>::default();
        let make = |v: usize, uv: Vec2| Vertex {
            pos: d.pos[v],
            normal: d.normal[v],
            uv,
            color: {
                let [r, g, b] = (self.tint)(&cage.coords[v]);
                [r, g, b, 255]
            },
            sky: 255,
            joints: cage.weights[v].map(|w| w.0),
            weights: quantize(cage.weights[v].map(|w| w.1)),
        };
        for t in &cage.triangles {
            let f = t.map(|k| field[cage.corners[k as usize].0 as usize]);
            let inside = f.iter().filter(|&&x| x > 0.0).count();
            if inside == 0 {
                continue;
            }
            let mut keep = |mesh: &mut Mesh, k: u32| {
                if whole[k as usize] == u32::MAX {
                    let (v, uv) = cage.corners[k as usize];
                    whole[k as usize] = mesh.push(make(v as usize, uv));
                }
                whole[k as usize]
            };
            if inside == 3 {
                let v = t.map(|k| keep(mesh, k));
                sewn.push((base + out.len() / 3, t.map(|k| cage.corners[k as usize].0)));
                out.extend(v);
                continue;
            }
            let mut cut = |mesh: &mut Mesh, a: u32, b: u32| {
                let key = (a.min(b), a.max(b));
                *split.entry(key).or_insert_with(|| {
                    let (a, b) = key;
                    let ((va, ua), (vb, ub)) = (cage.corners[a as usize], cage.corners[b as usize]);
                    let (fa, fb) = (field[va as usize], field[vb as usize]);
                    let k = fa / (fa - fb);
                    let (va, vb) = (va as usize, vb as usize);
                    let near = if k < 0.5 { va } else { vb };
                    let i = mesh.push(Vertex {
                        pos: d.pos[va].lerp(d.pos[vb], k),
                        normal: d.normal[va].lerp(d.normal[vb], k).normalize(),
                        ..make(near, ua.lerp(ub, k))
                    });
                    let base = cage.coords[va].base.lerp(cage.coords[vb].base, k);
                    place.insert(
                        i,
                        Coord {
                            base,
                            ..cage.coords[near]
                        },
                    );
                    i
                })
            };
            // Rotate so that corner 0 is the odd one out.
            let odd = (0..3).find(|&k| (f[k] > 0.0) == (inside == 1)).unwrap();
            let [a, b, c] = [t[odd], t[(odd + 1) % 3], t[(odd + 2) % 3]];
            let (ab, ac) = (cut(mesh, a, b), cut(mesh, a, c));
            if inside == 1 {
                let a = keep(mesh, a);
                out.extend([a, ab, ac]);
                rim.push((ab, ac));
            } else {
                let (b, c) = (keep(mesh, b), keep(mesh, c));
                out.extend([ab, b, c, ab, c, ac]);
                rim.push((ac, ab));
            }
        }
        mesh.triangles(self.material, out);
        d.sewn = sewn;
        self.lengthen(mesh, sk, &place, &mut rim);
        self.turn_in(mesh, &rim);
    }

    /// Grows skirts, trouser legs, and sleeves past the cage.
    fn lengthen(
        &self,
        mesh: &mut Mesh,
        sk: &Skeleton,
        place: &FxHashMap<u32, Coord>,
        rim: &mut Vec<(u32, u32)>,
    ) {
        #[derive(Clone, Copy, PartialEq)]
        enum End {
            Skirt(Skirt),
            Limb(f32, Vec3),
        }
        let end = |i: u32| -> Option<End> {
            let c = place.get(&i)?;
            if let Some(s) = self.skirt
                && (c.base.z - s.cut).abs() < 0.003
            {
                return Some(End::Skirt(s));
            }
            if c.side == 0.0 {
                return None;
            }
            let side = if c.side > 0.0 {
                Side::Left
            } else {
                Side::Right
            };
            let at = |b: Bone| sk.rest[side.of(b) as usize];
            if c.leg > 1.0 && self.longer[0] > 0.0 {
                let down = (at(Bone::FootL) - at(Bone::CalfL)).normalize();
                return Some(End::Limb(self.longer[0], down));
            }
            if c.arm > 1.0 && self.longer[1] > 0.0 {
                let down = (at(Bone::HandL) - at(Bone::ForearmL)).normalize();
                return Some(End::Limb(self.longer[1], down));
            }
            None
        };
        let mut rows = FxHashMap::<u32, Vec<u32>>::default();
        let mut inside = FxHashMap::default();
        let edges = std::mem::take(rim);
        for (a, b) in edges {
            let (Some(ea), Some(_)) = (end(a), end(b)) else {
                rim.push((a, b));
                continue;
            };
            let count = match ea {
                End::Skirt(s) => (s.length / 0.055).ceil() as usize,
                End::Limb(l, _) => (l / 0.03).ceil() as usize,
            };
            for i in [a, b] {
                if rows.contains_key(&i) {
                    continue;
                }
                let v = mesh.vertices[i as usize];
                let c = place[&i];
                let column = (1..=count)
                    .map(|k| {
                        let t = k as f32 / count as f32;
                        mesh.push(match ea {
                            End::Skirt(s) => self.hang_skirt(sk, &s, &v, &c, t),
                            End::Limb(l, dir) => Vertex {
                                pos: v.pos
                                    + dir * l * t
                                    + v.normal * 0.004 * noise(v.pos * 30.0 + t * 3.0, 9),
                                uv: v.uv - Vec2::Y * l * t * 2.0,
                                ..v
                            },
                        })
                    })
                    .collect();
                rows.insert(i, column);
            }
            let (ca, cb) = (&rows[&a], &rows[&b]);
            let (mut pa, mut pb) = (a, b);
            for k in 0..count {
                mesh.quad(self.material, [pb, pa, ca[k], cb[k]]);
                if matches!(ea, End::Skirt(_)) {
                    self.line(mesh, &mut inside, [pa, pb, cb[k], ca[k]]);
                }
                (pa, pb) = (ca[k], cb[k]);
            }
            rim.push((pa, pb));
        }
    }

    /// The inside of a free-hanging panel.  `inside` maps vertices to those
    /// behind them: quads must share these, or simplification stalls.
    fn line(&self, mesh: &mut Mesh, inside: &mut FxHashMap<u32, u32>, q: [u32; 4]) {
        let q = q.map(|i| {
            *inside.entry(i).or_insert_with(|| {
                let v = mesh.vertices[i as usize];
                let [r, g, b, _] = v.color;
                let dark = [r, g, b].map(|c| (c as f32 * 0.45) as u8);
                mesh.push(
                    Vertex {
                        // Deep enough that simplification keeps the layers apart.
                        pos: v.pos - v.normal * 0.010,
                        normal: -v.normal,
                        sky: 90,
                        ..v
                    }
                    .tint(dark),
                )
            })
        });
        mesh.quad(self.material, q);
    }

    fn hang_skirt(&self, sk: &Skeleton, s: &Skirt, v: &Vertex, c: &Coord, t: f32) -> Vertex {
        let out = Vec3::new(v.normal.x, v.normal.y, 0.0).normalize_or_zero();
        let d = s.length * t;
        let wave = (c.around * 7.0 + 2.0 * noise(Vec3::new(c.around, 0.0, 0.0), self.seed)).sin();
        let pos = v.pos - Vec3::Z * d + out * (s.flare * d + s.folds * t * wave);
        let hip = sk.rest[Bone::ThighL as usize];
        let knee = sk.rest[Bone::CalfL as usize].z;
        let legs = smoothstep(hip.z + 0.03, hip.z - 0.22, pos.z) * 0.92;
        let shin = smoothstep(knee + 0.06, knee - 0.16, pos.z) * 0.75;
        let left = smoothstep(-0.11, 0.11, pos.y);
        // Both shins share one weight each side; four joints must do.
        let (near, far) = if left > 0.5 {
            (Side::Left, 1.0 - left)
        } else {
            (Side::Right, left)
        };
        let main = legs * (1.0 - far);
        Vertex {
            pos,
            uv: v.uv - Vec2::Y * d * 2.0,
            joints: [
                Bone::Pelvis as u8,
                near.of(Bone::ThighL) as u8,
                near.of(Bone::CalfL) as u8,
                near.other().of(Bone::ThighL) as u8,
            ],
            weights: quantize([1.0 - legs, main * (1.0 - shin), main * shin, legs * far]),
            ..*v
        }
    }

    /// Folds the cut edges inward, so that cuffs show their thickness.
    fn turn_in(&self, mesh: &mut Mesh, rim: &[(u32, u32)]) {
        if self.hem <= 0.0 {
            return;
        }
        // Direction from the edge into the garment.
        let mut into = FxHashMap::<u32, Vec3>::default();
        for &(a, b) in rim {
            let (va, vb) = (mesh.vertices[a as usize], mesh.vertices[b as usize]);
            let dir = va.normal.cross(vb.pos - va.pos);
            *into.entry(a).or_default() += dir;
            *into.entry(b).or_default() += dir;
        }
        let mut lips = FxHashMap::default();
        let mut order: Vec<u32> = into.keys().copied().collect();
        order.sort_unstable();
        for i in order {
            let v = mesh.vertices[i as usize];
            let dir = into[&i].normalize_or_zero();
            let shade = |k: f32| {
                let [r, g, b, _] = v.color;
                [r, g, b].map(|c| (c as f32 * k) as u8)
            };
            let edge = mesh.push(Vertex { normal: -dir, ..v });
            let inner = v.pos - v.normal * self.hem;
            let lip = mesh.push(
                Vertex {
                    pos: inner,
                    normal: -dir,
                    ..v
                }
                .tint(shade(0.7)),
            );
            let back = mesh.push(
                Vertex {
                    pos: inner - v.normal * 0.006 + dir * 0.016,
                    normal: -v.normal,
                    sky: 40,
                    ..v
                }
                .tint(shade(0.3)),
            );
            lips.insert(i, [edge, lip, back]);
        }
        for &(a, b) in rim {
            let (p, q) = (lips[&a], lips[&b]);
            mesh.quad(self.material, [q[0], p[0], p[1], q[1]]);
            mesh.quad(self.material, [q[1], p[1], p[2], q[2]]);
        }
    }
}
