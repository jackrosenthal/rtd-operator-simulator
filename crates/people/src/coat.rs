//! Coats made from the tops of photographed people, who dress for spring.

use std::f32::consts::{PI, TAU};

use glam::{IVec3, Vec2, Vec3};
use rand::RngExt;
use rand::seq::IndexedRandom;
use rand_pcg::Pcg32;
use rtd_passengers::Outfit;
use rtd_render::{MaterialId, srgb};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::appearance::{Appearance, Clothes};
use crate::bones::{BONES, Bone, Side};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex};
use crate::toddler::TODDLER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coat {
    /// Quilted down.
    Puffer,
    /// Quilted, without sleeves.
    Vest,
    /// A smooth ski or rain jacket.
    Shell,
    Fleece,
    /// As the library made it.
    Parka,
    Overcoat,
}

/// Above this warmth everybody wears a coat.
pub(crate) const COLD: f32 = 0.74;

impl Coat {
    pub fn choose(a: &Appearance, r: &mut Pcg32) -> Option<Self> {
        use Coat::*;
        let (k, warm) = (r.random::<f32>(), a.look.warmth);
        let child = a.age < 14;
        let pick = |all: &[(f32, Coat)]| {
            let mut k = k;
            all.iter()
                .find(|(share, _)| {
                    k -= share;
                    k < 0.0
                })
                .map(|c| c.1)
        };
        let formal = matches!(
            a.look.outfit,
            Outfit::Office | Outfit::Suit | Outfit::Dressy
        );
        match (a.clothes, a.look.outfit) {
            _ if warm > COLD && a.age < TODDLER => Some(Puffer),
            (Clothes::Airport, _) if warm < COLD => None,
            (Clothes::Operator, _) if warm < 0.55 => None,
            (Clothes::Operator, _) => Some(Parka),
            (_, Outfit::Security | Outfit::HighVisibility) => None,
            (_, Outfit::Scrubs) if warm < COLD => None,
            (Clothes::Ski, _) => pick(&[(0.50, Shell), (0.28, Puffer), (1.0, Parka)]),
            _ if warm > COLD && child => pick(&[(0.75, Puffer), (1.0, Shell)]),
            _ if warm > COLD && formal => {
                pick(&[(0.55, Overcoat), (0.25, Puffer), (0.1, Shell), (1.0, Parka)])
            }
            _ if warm > COLD => pick(&[
                (0.46, Puffer),
                (0.20, Shell),
                (0.06, Fleece),
                (0.05, Overcoat),
                (1.0, Parka),
            ]),
            _ if warm > 0.52 && !child => {
                pick(&[(0.10, Vest), (0.16, Fleece), (0.12, Shell), (0.08, Puffer)])
            }
            _ => None,
        }
    }

    /// The outfit in the library which is this coat.
    pub fn whole(self) -> Option<&'static str> {
        match self {
            Coat::Parka => Some("Parka"),
            Coat::Overcoat => Some("Overcoat"),
            _ => None,
        }
    }

    fn material(self, m: &Materials) -> MaterialId {
        match self {
            Coat::Puffer | Coat::Vest => m.quilt,
            Coat::Fleece => m.cloth(slot::TOP, Fabric::Fleece),
            _ => m.cloth(slot::TOP, Fabric::Nylon),
        }
    }

    /// Meters which the cloth stands off the clothes below.
    fn thickness(self) -> f32 {
        match self {
            Coat::Puffer => 0.021,
            Coat::Vest => 0.016,
            Coat::Shell => 0.011,
            _ => 0.007,
        }
    }

    /// Linear.
    pub fn color(self, a: &Appearance, r: &mut Pcg32) -> [f32; 3] {
        const DARK: &[u32] = &[
            0x1c1d20, 0x1c1d20, 0x232428, 0x1f2738, 0x26324a, 0x3a3d42, 0x3d4233, 0x4a4f3c,
        ];
        const BRIGHT: &[u32] = &[
            0x7a2830, 0x9c3a32, 0x2f5a86, 0x2c6670, 0x5b4a72, 0x9a7a52, 0xb9b4a8, 0x8b9096,
            0x35583f, 0xb07a2e, 0x8a5168,
        ];
        const SKI: &[u32] = &[
            0x1f6f9e, 0xc4552a, 0x2a7a5a, 0xd0a030, 0x8c2f3d, 0x2b3550, 0x4fa0a8, 0x6a4a8a,
            0x202226, 0x9fb23a, 0xc9ccd0, 0x3a4046,
        ];
        let dark = match self {
            Coat::Overcoat => 0.9,
            _ if a.clothes == Clothes::Ski => 0.0,
            _ if a.age < 14 => 0.25,
            _ => 0.62,
        };
        let from = if a.clothes == Clothes::Ski {
            SKI
        } else if r.random::<f32>() < dark {
            DARK
        } else {
            BRIGHT
        };
        srgb(*from.choose(r).unwrap())
    }

    /// Dresses `near` and `far`, whose vertices match.  `cloth` tells how a
    /// material of `near` takes part, and `own` is the photographed top, whose
    /// folds a smooth coat keeps.  Returns the coat's material.
    #[allow(clippy::too_many_arguments)]
    pub fn sew(
        self,
        near: &mut Mesh,
        far: &mut Mesh,
        rest: &[Vec3],
        m: &Materials,
        color: [f32; 3],
        own: Option<MaterialId>,
        cloth: impl Fn(MaterialId) -> Cloth,
    ) -> Option<MaterialId> {
        if self.whole().is_some() {
            return None;
        }
        let arm = |v: &Vertex| on_arm(v).is_some();
        // Sleeves, and yokes at the shoulders.
        let chest = rest[Bone::Chest as usize].z;
        let outer = |v: &Vertex| arm(v) || v.pos.z > chest && v.pos.y.abs() > 0.085;
        let taken = near.take(|material, t| match cloth(material) {
            Cloth::Top => self != Coat::Vest || !t.iter().any(|v| arm(v)),
            Cloth::Inner => self != Coat::Vest && t.iter().all(|v| outer(v)),
            Cloth::Other => false,
        });
        let key = |p: Vec3| (p * 5_000.0).round().as_ivec3();
        // Edges which one triangle has: cuffs, hems, and collars.
        let mut edges = FxHashMap::<[IVec3; 2], u32>::default();
        let mut normals = FxHashMap::<IVec3, Vec3>::default();
        for t in &taken {
            let p = t.map(|i| key(near.vertices[i as usize].pos));
            for k in 0..3 {
                let mut e = [p[k], p[(k + 1) % 3]];
                e.sort_unstable_by_key(|p| p.to_array());
                *edges.entry(e).or_default() += 1;
                *normals.entry(p[k]).or_default() += near.vertices[t[k] as usize].normal;
            }
        }
        let rim: FxHashSet<IVec3> = edges
            .into_iter()
            .filter(|(_, n)| *n == 1)
            .flat_map(|e| e.0)
            .collect();
        let thick = self.thickness();
        let shift = |v: &Vertex| {
            let k = key(v.pos);
            let n = normals
                .get(&k)
                .map_or(v.normal, |n| n.normalize_or(v.normal));
            let mut t = if rim.contains(&k) {
                0.004_f32.min(thick)
            } else {
                thick
            };
            // Little room is left under the arms.
            if let Some(side) = on_arm(v) {
                t *= 1.0 - 0.45 * (-n.y * side.sign() - n.z).clamp(0.0, 1.0);
            }
            v.pos + n * t
        };
        let own = own.filter(|_| self == Coat::Shell);
        let material = own.unwrap_or_else(|| self.material(m));
        let far_color = color.map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
        let mut made = FxHashMap::<(u32, Option<Side>, bool), u32>::default();
        let mut moved = FxHashSet::default();
        for t in taken {
            let side = {
                let mut sides = t.iter().map(|&i| on_arm(&near.vertices[i as usize]));
                let first = sides.next().flatten();
                first.filter(|s| sides.all(|o| o == Some(*s)))
            };
            let spots = t.map(|i| chart(near.vertices[i as usize].pos, side, rest));
            let wraps = spots
                .iter()
                .any(|a| spots.iter().any(|b| (a.x - b.x).abs() > PI));
            let mut out = [0; 3];
            for k in 0..3 {
                let wrap = wraps && spots[k].x < 0.0;
                out[k] = *made.entry((t[k], side, wrap)).or_insert_with(|| {
                    let mut v = near.vertices[t[k] as usize];
                    if moved.insert(t[k]) {
                        let f = &mut far.vertices[t[k] as usize];
                        f.pos = shift(&v);
                        *f = f.tint(far_color);
                    }
                    v.pos = shift(&v);
                    if own.is_some() {
                        return near.push(v);
                    }
                    let around = spots[k].x + if wrap { TAU } else { 0.0 };
                    // Whole turns, so that the cloth meets behind.
                    let turns = if side.is_some() { 1.0 } else { 3.0 };
                    v.uv = Vec2::new(around / TAU * turns, spots[k].y / TILE);
                    near.push(v)
                });
            }
            near.triangles(material, out);
        }
        Some(material)
    }
}

/// Height of an image of the quilt, in meters.
const TILE: f32 = 0.26;

pub(crate) enum Cloth {
    Top,
    /// A shirt, or sleeves of another color.
    Inner,
    Other,
}

/// Whether a vertex moves with the upper or lower arm most.
fn on_arm(v: &Vertex) -> Option<Side> {
    let top = (0..4).max_by_key(|&k| v.weights[k])?;
    Side::BOTH.into_iter().find(|s| {
        [
            Bone::UpperArmL,
            Bone::UpperArmTwistL,
            Bone::ForearmL,
            Bone::ForearmTwistL,
            Bone::HandL,
        ]
        .iter()
        .any(|b| s.of(*b) as u8 == v.joints[top])
    })
}

/// Angle around the trunk or the arm, and the distance along.
fn chart(p: Vec3, side: Option<Side>, rest: &[Vec3]) -> Vec2 {
    debug_assert!(rest.len() >= BONES);
    let at = |b: Bone| rest[b as usize];
    match side {
        None => {
            let c = at(Bone::Spine2);
            Vec2::new((p.y - c.y).atan2(p.x - c.x), p.z)
        }
        Some(s) => {
            let (from, to) = (at(s.of(Bone::UpperArmL)), at(s.of(Bone::HandL)));
            let axis = (to - from).normalize();
            let q = p - from;
            let ahead = Vec3::X.reject_from_normalized(axis).normalize();
            let up = axis.cross(ahead);
            Vec2::new(q.dot(up).atan2(q.dot(ahead)), q.dot(axis))
        }
    }
}
