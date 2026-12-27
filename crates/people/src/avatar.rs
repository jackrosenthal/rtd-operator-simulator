//! Fits photographed avatars to an [`Appearance`]: picks a body and a head,
//! joins them, and changes build, height, features, and colors.

use std::f32::consts::TAU;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::{Mat3, Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_distr::StandardNormal;
use rand_pcg::Pcg32;
use rtd_core::people::{self as pack, Avatar, Region, Sheet};
use rtd_passengers::{FacialHair, Gender, Hair, HairColor, Headwear, Outfit};
use rtd_render::MaterialId;
use rustc_hash::FxHashMap;

use crate::appearance::{Appearance, Clothes, Shoes};
use crate::bones::{BONES, Bone, Side, Skeleton};
use crate::coat::{COLD, Cloth, Coat};
use crate::library::{Library, Loaded, Years, slot_of};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex};
use crate::noise::{lerp, smoothstep};
use crate::toddler::TODDLER;
use crate::{outfit, shoes};

/// A person made of photographed parts.
pub(crate) struct Fitted {
    pub skeleton: Skeleton,
    pub head: Mesh,
    pub body: Mesh,
    /// The same, with the colors of the images in the vertices.
    pub far: [Mesh; 2],
    pub colors: [[f32; 3]; 7],
    /// Keep the images while the person is drawn.
    pub parts: Vec<Arc<Loaded>>,
    /// Vertices of the bare head, for fitting hats.
    pub skull: Vec<Vec3>,
    /// The library's outfit has a hat.
    pub hatted: bool,
    /// The library's hard hat, which the hair must fit under.
    pub helmet: bool,
    /// The library's shoes are left out, for boots.
    pub barefoot: bool,
    pub seed: u32,
    pub coat: Option<Coat>,
    /// Cloth of a coat which the library does not have.
    pub sewn: Option<MaterialId>,
}

pub(crate) fn man(a: &Appearance) -> bool {
    !woman(a)
}

fn woman(a: &Appearance) -> bool {
    match a.gender {
        Gender::Woman => true,
        Gender::Man => false,
        Gender::Nonbinary => a.look.seed.is_multiple_of(2),
    }
}

/// Names of outfits in the library, from the most fitting.
fn wanted(a: &Appearance, coat: Option<Coat>) -> Vec<&'static str> {
    let warm = a.look.warmth;
    if let Some(coat) = coat {
        return match coat.whole() {
            Some(whole) => vec![whole],
            None => vec!["Outdoor", "Casual", "SchoolClothes", "Layered", "Office"],
        };
    }
    match a.clothes {
        Clothes::Airport if warm < COLD => return vec!["Airport"],
        Clothes::Operator => return vec!["Operator"],
        _ => {}
    }
    match a.look.outfit {
        _ if (14..18).contains(&a.age) && warm < COLD => vec!["SchoolClothes", "Athletic"],
        Outfit::Casual => vec!["Casual"],
        Outfit::Office => vec!["Office", "Dressy", "Casual"],
        Outfit::Suit => vec!["Suit", "Office"],
        Outfit::Scrubs => vec!["Scrubs"],
        Outfit::HighVisibility => vec!["HighVisibility"],
        Outfit::Kitchen => vec!["Kitchen", "Retail", "Casual"],
        Outfit::Retail => vec!["Retail", "Casual"],
        Outfit::Security => vec!["Security"],
        Outfit::SchoolClothes => vec!["SchoolClothes", "Casual"],
        Outfit::Athletic | Outfit::TeamJersey => vec!["Athletic", "SchoolClothes", "Casual"],
        Outfit::Outdoor => vec!["Outdoor", "Casual", "Layered"],
        Outfit::Dressy => vec!["Dressy", "Office", "Suit"],
        Outfit::Layered => vec!["Layered", "Outdoor", "Casual"],
    }
}

fn covers(avatar: &Avatar, a: &Appearance) -> bool {
    let head = &*avatar.about.wears;
    match a.look.headwear {
        Headwear::Hijab => head == "Hijab",
        _ => head != "Hijab",
    }
}

fn body(list: &[Avatar], a: &Appearance, coat: Option<Coat>, r: &mut Pcg32) -> Option<usize> {
    let wanted = wanted(a, coat);
    // Sleeves and trousers show below a new coat.
    let sewn = coat.is_some_and(|c| c.whole().is_none());
    let woman = woman(a);
    let child = a.age < 14;
    let mut best = (f32::MAX, None);
    for (k, v) in list.iter().enumerate() {
        let t = &v.about;
        let luck = r.random_range(0.0..1.3f32);
        if t.outfits.is_empty() || t.woman != woman || (t.age < 14) != child {
            continue;
        }
        if t.whole && !covers(v, a) || a.look.headwear == Headwear::Hijab && t.wears != "Hijab" {
            continue;
        }
        if (14..18).contains(&a.age) && t.whole && !t.beard.is_empty() {
            continue;
        }
        if t.whole && f32::from(t.tone.abs_diff(a.look.skin_tone)) > 4.0 {
            continue;
        }
        // Toddlers wear long pants and shoes.
        if a.age < TODDLER && t.bare {
            continue;
        }
        let rank = wanted.iter().position(|w| t.outfits.iter().any(|o| o == w));
        let warm = a.look.warmth;
        let warm = if sewn { warm.clamp(0.66, 0.70) } else { warm };
        let off = (t.warmth[0] - warm).max(warm - t.warmth[1]).max(0.0);
        let age = (f32::from(t.age) - f32::from(a.age)).abs() / 30.0;
        let score = rank.map_or(if child { 1.0 } else { 6.0 }, |r| {
            r as f32 * if sewn { 0.25 } else { 0.9 }
        }) + off * if sewn { 30.0 } else { 7.0 }
            + age * 1.1
            + if t.whole { 0.5 } else { 0.0 }
            + luck;
        if score < best.0 {
            best = (score, Some(k));
        }
    }
    best.1
}

fn hair_miss(have: &str, a: &Appearance) -> f32 {
    use Hair::*;
    let hidden = !matches!(a.look.headwear, Headwear::None | Headwear::Hijab);
    let long = |h: &str| matches!(h, "Long" | "Ponytail" | "Medium" | "Bun" | "Curly");
    if hidden && matches!(have, "Locs" | "Coily" | "Curly") {
        return 6.0;
    }
    if matches!(a.look.headwear, Headwear::Turban | Headwear::Headwrap) {
        // All of the hair is wrapped.
        return match have {
            "Bald" | "Buzzed" => 0.0,
            "Short" | "Bun" => 0.6,
            _ => 7.0,
        };
    }
    let near: &[&str] = match a.look.hair {
        Bald => &["Bald", "Buzzed"],
        Buzzed => &["Buzzed", "Short", "Bald"],
        Short => &["Short", "Buzzed", "Medium"],
        Medium => &["Medium", "Short", "Long"],
        Long => &["Long", "Medium", "Ponytail"],
        Ponytail => &["Ponytail", "Bun", "Long"],
        Bun => &["Bun", "Ponytail"],
        Curly => &["Curly", "Coily", "Medium"],
        Coily => &["Coily", "Curly", "Buzzed"],
        Braids => &["Locs", "Ponytail", "Curly", "Bun"],
        Locs => &["Locs", "Coily", "Curly"],
    };
    match near.iter().position(|n| *n == have) {
        Some(k) => k as f32 * 0.6,
        None if long(have) == long(&format!("{:?}", a.look.hair)) => 1.7,
        None => 2.6,
    }
}

fn head(list: &[Avatar], a: &Appearance, r: &mut Pcg32, body: usize) -> usize {
    if list[body].about.whole {
        return body;
    }
    let woman = woman(a);
    let child = a.age < 14;
    let gray = matches!(a.look.hair_color, HairColor::Gray | HairColor::White);
    let span = if gray || a.age > 60 { 8.0 } else { 12.0 };
    let mut best = (f32::MAX, body);
    for (k, v) in list.iter().enumerate() {
        let t = &v.about;
        let luck = r.random_range(0.0..1.6f32);
        if !t.head || t.woman != woman || (t.age < 14) != child || !covers(v, a) {
            continue;
        }
        let hat = match (&*t.wears, a.look.headwear) {
            ("", _) => 0.0,
            ("Cap", Headwear::Cap) | ("Beanie", Headwear::Beanie) => -1.5,
            _ => continue,
        };
        let tone = f32::from(t.tone.abs_diff(a.look.skin_tone));
        // Creases and gray hair make a head older.
        let mut age = f32::from(a.age.min(54)) - f32::from(t.age.min(54));
        let teen = (14..18).contains(&a.age);
        if teen && matches!(&*t.beard, "Beard" | "Mustache" | "Stubble") {
            continue;
        }
        if teen {
            age *= 1.8;
        }
        let east = match (t.east_asian, a.features[1]) {
            (true, f) => (0.75 - f).max(0.0) * 4.0,
            (false, f) => (f - 0.55).max(0.0) * 5.0,
        };
        let beard = match (&*t.beard, a.look.facial_hair) {
            ("Beard", FacialHair::Beard)
            | ("Stubble", FacialHair::Stubble)
            | ("", FacialHair::None) => 0.0,
            ("Mustache", FacialHair::Mustache) => -1.0,
            ("Stubble", FacialHair::None) | ("", FacialHair::Stubble) => 0.6,
            ("Stubble", FacialHair::Beard) | ("Beard", FacialHair::Stubble) => 0.8,
            _ => 1.6,
        };
        let score = hat
            + (tone - 1.0).max(0.0) * 0.75
            + (age.abs() / span).min(4.0)
            + east
            + beard
            + hair_miss(&t.hair, a)
            + luck;
        if score < best.0 {
            best = (score, k);
        }
    }
    best.1
}

/// Scales along and across each bone, about its joint.
struct Build {
    from: Vec<Vec3>,
    to: Vec<Vec3>,
    scale: [Mat3; BONES],
    /// Forward swell of the belly, in meters, and how high.
    belly: f32,
    waist: f32,
    /// Extra length of the thigh across, for hips.
    size: f32,
}

fn stretch(axis: Vec3, along: f32, across: f32) -> Mat3 {
    let d = axis.normalize_or(Vec3::Z);
    let outer = Mat3::from_cols(d * d.x, d * d.y, d * d.z);
    Mat3::from_diagonal(Vec3::splat(across)) + outer * (along - across)
}

impl Build {
    fn new(v: &Avatar, a: &Appearance, z: &mut impl FnMut() -> f32) -> Self {
        let from: Vec<Vec3> = v.joints.iter().map(|&p| p.into()).collect();
        let tall = from[BONES].z;
        let size = a.body.height / tall;
        let bmi = a.body.mass / a.body.height.powi(2);
        // What the avatar would weigh, by eye.
        let own = if v.about.age < 14 {
            17.5
        } else if v.about.woman {
            21.5
        } else {
            23.5
        };
        let old = smoothstep(55.0, 85.0, f32::from(a.age));
        let m = (bmi / own).clamp(0.72, 2.1);
        let fat = (m - 1.0).max(0.0);
        // Children keep large heads, and long people have long legs.
        let head = size.powf(0.35).clamp(0.90, 1.05) * (1.0 + 0.012 * z());
        let head = head * if a.age < TODDLER { 1.18 } else { 1.0 };
        let hand = size.powf(0.8);
        let leg = size.powf(1.12);
        let trunk = {
            let legs = from[Bone::ThighL as usize].z;
            let top = tall - from[Bone::Head as usize].z;
            let rest = tall - legs - top;
            (a.body.height - legs * leg - top * head) / rest
        };
        let young = youth(a);
        let wide = z() * 0.018 - 0.055 * young;
        let radial = |power: f32| m.powf(power) * size;
        let mut scale = [Mat3::IDENTITY; BONES];
        let mut set = |b: Bone, q: Mat3| scale[b as usize] = q;
        let torso = |width: f32, depth: f32| Mat3::from_diagonal(Vec3::new(depth, width, trunk));
        set(Bone::Pelvis, torso(radial(0.50), radial(0.55)));
        set(Bone::Spine1, torso(radial(0.62), radial(0.66)));
        set(Bone::Spine2, torso(radial(0.55 + 0.05 * old), radial(0.60)));
        set(
            Bone::Chest,
            torso(radial(0.36) * (1.0 + wide), radial(0.50)),
        );
        let neck = stretch(Vec3::Z, trunk, m.powf(0.30) * size.powf(0.75));
        set(Bone::Neck1, neck);
        set(
            Bone::Neck2,
            stretch(Vec3::Z, trunk, m.powf(0.22) * size.powf(0.55)),
        );
        for b in [Bone::Head, Bone::Jaw, Bone::EyeL, Bone::EyeR] {
            set(b, Mat3::from_diagonal(Vec3::splat(head)));
        }
        for side in Side::BOTH {
            let at = |b: Bone| from[side.of(b) as usize];
            let mut set = |b: Bone, q: Mat3| scale[side.of(b) as usize] = q;
            set(
                Bone::ClavicleL,
                torso(radial(0.18) * (1.0 + wide), radial(0.45)),
            );
            let arm = at(Bone::ForearmL) - at(Bone::UpperArmL);
            let q = stretch(arm, size, radial(0.50) * (1.0 - 0.08 * young));
            set(Bone::UpperArmTwistL, q);
            set(Bone::UpperArmL, q);
            let arm = at(Bone::HandL) - at(Bone::ForearmL);
            set(Bone::ForearmL, stretch(arm, size, radial(0.33)));
            set(Bone::ForearmTwistL, stretch(arm, size, radial(0.24)));
            let hands = Mat3::from_diagonal(Vec3::splat(hand * m.powf(0.10)));
            scale[side.of(Bone::HandL) as usize..=side.of(Bone::Pinky3L) as usize].fill(hands);
            let mut set = |b: Bone, q: Mat3| scale[side.of(b) as usize] = q;
            let thigh = at(Bone::CalfL) - at(Bone::ThighL);
            set(Bone::ThighL, stretch(thigh, leg, radial(0.46)));
            let calf = at(Bone::FootL) - at(Bone::CalfL);
            set(Bone::CalfL, stretch(calf, leg, radial(0.30)));
            let foot = Mat3::from_diagonal(Vec3::new(size, size * m.powf(0.12), size));
            set(Bone::FootL, foot);
            set(Bone::ToesL, foot);
        }
        let mut to = from.clone();
        to[0].z = 0.0;
        for i in 1..BONES {
            let p = Bone::PARENT[i] as usize;
            to[i] = to[p] + scale[p] * (from[i] - from[p]);
        }
        let mut done = Self {
            from,
            to,
            scale,
            belly: (0.115 * (fat / 0.7).min(1.4) * if v.about.woman { 0.75 } else { 1.0 }
                + 0.02 * old)
                .max(if a.pregnant { 0.125 } else { 0.0 }),
            waist: if a.pregnant { 0.05 } else { 0.03 },
            size,
        };
        let extra: Vec<Bone> = [Bone::Head, Bone::ToesL, Bone::ToesR]
            .into_iter()
            .chain(
                Side::BOTH
                    .into_iter()
                    .flat_map(|s| (0..5).map(move |f| Bone::ALL[s.finger(f, 2)])),
            )
            .collect();
        for (k, b) in extra.into_iter().enumerate() {
            done.to[BONES + k] = done.on(b as usize, done.from[BONES + k]);
        }
        done
    }

    fn on(&self, bone: usize, p: Vec3) -> Vec3 {
        self.to[bone] + self.scale[bone] * (p - self.from[bone])
    }

    fn apply(&self, p: Vec3, joints: [u8; 4], weights: [u8; 4]) -> Vec3 {
        let mut out = Vec3::ZERO;
        let mut trunk = 0.0;
        for (j, w) in joints.into_iter().zip(weights) {
            if w > 0 {
                let w = f32::from(w) / 255.0;
                out += self.on(j as usize, p) * w;
                if j <= Bone::Chest as u8 {
                    trunk += w;
                }
            }
        }
        if self.belly > 0.0 && trunk > 0.0 {
            // A round belly, fullest a little above the hips.
            let spine = self.from[Bone::Spine1 as usize];
            let q = p - spine;
            let up = (q.z - self.waist) / if q.z > self.waist { 0.17 } else { 0.13 };
            let side = q.y / 0.16;
            let ahead = smoothstep(-0.05, 0.09, q.x);
            let k = (-(up * up) - side * side).exp();
            out.x += self.belly * self.size * k * ahead * trunk;
            out.y += q.y.signum()
                * self.belly
                * 0.30
                * (-(up * up)).exp()
                * smoothstep(0.03, 0.13, q.y.abs())
                * trunk;
        }
        out
    }

    /// Normals turn against the stretch.
    fn normal(&self, n: Vec3, joints: [u8; 4], weights: [u8; 4]) -> Vec3 {
        let k = (0..4).max_by_key(|&k| weights[k]).unwrap();
        (self.scale[joints[k] as usize].inverse().transpose() * n).normalize_or(n)
    }
}

/// Small changes to a face, so that people who share a head differ.
struct Features {
    eyes: [Vec3; 2],
    jaw: f32,
    long: f32,
    nose: [f32; 3],
    cheek: f32,
    chin: f32,
    brow: f32,
    lips: f32,
    skull: f32,
    old: f32,
    young: f32,
}

/// How much younger than the library's people of the same kind: from 0 for
/// adults to 1 at 13, and more for toddlers, whom older children stand in for.
fn youth(a: &Appearance) -> f32 {
    match a.age {
        ..TODDLER => 2.6,
        TODDLER..14 => 0.0,
        age => smoothstep(19.5, 13.0, f32::from(age)),
    }
}

impl Features {
    fn new(v: &Avatar, a: &Appearance, z: &mut impl FnMut() -> f32) -> Self {
        let bmi = a.body.mass / a.body.height.powi(2);
        let k = if a.age < 14 { 0.5 } else { 1.0 };
        let full = ((bmi - 23.0) / 14.0).clamp(-0.5, 1.0);
        Self {
            eyes: [Bone::EyeL, Bone::EyeR].map(|b| v.joints[b as usize].into()),
            jaw: 0.045 * z() * k + 0.075 * full,
            long: 0.035 * z() * k,
            nose: [0.11 * z() * k, 0.0032 * z() * k, 0.0025 * z() * k],
            cheek: 0.0016 * z() * k + 0.0055 * if a.age < TODDLER { 2.4 } else { full },
            chin: 0.0028 * z() * k,
            brow: 0.0016 * z() * k,
            lips: 0.10 * z() * k,
            skull: 0.02 * z(),
            young: youth(a),
            old: smoothstep(
                0.0,
                30.0,
                f32::from(a.age) - f32::from(v.about.age).max(45.0),
            ),
        }
    }

    /// In the avatar's shape as modeled, with the eyes at rest.
    fn apply(&self, p: Vec3) -> Vec3 {
        let mid = (self.eyes[0] + self.eyes[1]) * 0.5;
        let q = p - mid;
        if q.z < -0.19 {
            return p;
        }
        let near = self.eyes.map(|e| (p - e - Vec3::X * 0.008).length());
        let free = smoothstep(0.017, 0.034, near[0].min(near[1]));
        let head = smoothstep(-0.17, -0.10, q.z);
        let bump = |c: Vec3, r: Vec3| (-((q - c) / r).length_squared()).exp();
        let mut d = Vec3::ZERO;
        let low = smoothstep(-0.02, -0.085, q.z);
        let front = smoothstep(-0.12, -0.03, q.x);
        d.y += q.y * ((self.jaw - 0.07 * self.young) * low * front + self.skull);
        // The lower face grows last.
        d.z -= q.z * 0.07 * self.young * smoothstep(-0.015, -0.06, q.z) * front;
        d.z += q.z * self.long * smoothstep(-0.015, -0.06, q.z) * front;
        let nose = bump(
            Vec3::new(0.024, 0.0, -0.040),
            Vec3::new(0.030, 0.021, 0.022),
        );
        d.y += q.y * self.nose[0] * nose * 1.6;
        d.x += (self.nose[1] - 0.0035 * self.young) * nose;
        d.z += (self.nose[2] - 0.0035 * self.old) * nose;
        for s in [1.0, -1.0] {
            let c = Vec3::new(-0.008, 0.044 * s, -0.052);
            let k = bump(c, Vec3::new(0.035, 0.020, 0.026));
            // Cheeks sink with age.
            d += Vec3::new(0.5, 0.8 * s, 0.0) * k * (self.cheek - 0.003 * self.old);
            let jowl = bump(
                Vec3::new(-0.015, 0.040 * s, -0.092),
                Vec3::new(0.03, 0.018, 0.018),
            );
            d += Vec3::new(0.1, 0.5 * s, -0.8) * jowl * 0.005 * self.old;
        }
        d.x += self.chin * bump(Vec3::new(0.012, 0.0, -0.105), Vec3::new(0.03, 0.025, 0.020));
        d.x += (self.brow - 0.0025 * self.young)
            * bump(Vec3::new(0.02, 0.0, 0.022), Vec3::new(0.03, 0.06, 0.014));
        let mouth = bump(Vec3::new(0.015, 0.0, -0.070), Vec3::new(0.03, 0.03, 0.012));
        d.z += (q.z + 0.070) * self.lips * mouth;
        p + d * free * head
    }
}

/// Meters from the neck's joint back to where only hair hangs.
const NECK: f32 = 0.07;

/// The edge where a head ends, as heights by direction around the neck.
struct Rim([f32; Rim::N]);

impl Rim {
    const N: usize = 24;

    fn sector(p: Vec3, neck: Vec3) -> usize {
        let a = (p.y - neck.y).atan2(p.x - neck.x + 0.01);
        ((a / TAU).rem_euclid(1.0) * Self::N as f32) as usize % Self::N
    }

    fn new(l: &Loaded, v: &Avatar) -> Option<Self> {
        let neck: Vec3 = v.joints[Bone::Neck1 as usize].into();
        let top = v.joints[Bone::Head as usize][2];
        let m = &l.mesh;
        let key = |i: u32| m.positions[i as usize].map(|x| (x * 1e4).round() as i32);
        let mut edges = FxHashMap::<[[i32; 3]; 2], u32>::default();
        for part in m.parts.iter().filter(|p| p.sheet == Sheet::Head) {
            for t in part.indices.as_chunks::<3>().0 {
                for k in 0..3 {
                    let mut e = [key(t[k]), key(t[(k + 1) % 3])];
                    e.sort_unstable();
                    *edges.entry(e).or_default() += 1;
                }
            }
        }
        let mut z = [f32::NAN; Self::N];
        for (e, n) in edges {
            for p in e {
                let p = Vec3::from(p.map(|x| x as f32 / 1e4));
                if n == 1 && p.z < top {
                    let s = &mut z[Self::sector(p, neck)];
                    *s = s.min(p.z);
                }
            }
        }
        if z.iter().filter(|z| z.is_finite()).count() < 8 {
            return None;
        }
        let known = z;
        for (k, z) in z.iter_mut().enumerate() {
            if z.is_nan() {
                let near = (0..Self::N)
                    .filter(|&i| known[i].is_finite())
                    .min_by_key(|&i| {
                        let d = i.abs_diff(k);
                        d.min(Self::N - d)
                    });
                *z = known[near?];
            }
        }
        Some(Self(z))
    }
}

/// The top of the clothes around a neck, by direction as in [`Rim`]: the height,
/// and meters from the neck's joint to the skin inside.
struct Collar([(f32, f32); Rim::N]);

impl Collar {
    fn new(rim: &Rim, l: &Loaded, neck: Vec3) -> Self {
        let m = &l.mesh;
        let points = |keep: fn(&pack::Part) -> bool| {
            let parts = m.parts.iter().filter(move |p| keep(p));
            let ids = parts.flat_map(|p| &p.indices);
            ids.map(move |&i| Vec3::from(m.positions[i as usize]))
        };
        let out = |p: Vec3| p.truncate().distance(neck.truncate());
        let mut top = rim.0;
        for p in points(|p| p.sheet == Sheet::Body && p.region != Region::Inner) {
            if out(p) < 0.11 && (p.z - neck.z).abs() < 0.12 {
                let s = &mut top[Rim::sector(p, neck)];
                *s = s.max(p.z.min(neck.z + 0.07));
            }
        }
        let mut edge = top.map(|z| (z, f32::MAX));
        let mut gaps = [f32::MAX; Rim::N];
        for p in points(|p| p.sheet == Sheet::Head && p.region == Region::Face) {
            let s = Rim::sector(p, neck);
            let gap = (p.z - top[s]).abs();
            if p.x > neck.x - NECK && gap < gaps[s] {
                gaps[s] = gap;
                edge[s].1 = out(p);
            }
        }
        Self(edge)
    }

    /// Moves skin of another head at `p` inside.
    fn tuck(&self, p: Vec3, neck: Vec3) -> Vec3 {
        let (top, radius) = self.0[Rim::sector(p, neck)];
        let out = (p - neck).truncate();
        let much = (out.length() - radius + 0.002).clamp(0.0, 0.02);
        // Chins reach farther than collars.
        let behind = smoothstep(0.03, 0.0, out.x);
        let under = smoothstep(-0.025, 0.0, top - p.z);
        (out.normalize_or_zero() * -much * behind * under).extend(0.0)
    }
}

/// How far the neck of another head reaches from the neck's joint, by direction
/// as in [`Rim`], and by height in steps of 5 mm.
struct Stem([[f32; Stem::N]; Rim::N]);

impl Stem {
    const N: usize = 64;

    fn step(p: Vec3, neck: Vec3) -> usize {
        ((p.z - neck.z + 0.16).max(0.0) / 0.005) as usize
    }

    fn new(l: &Loaded, shift: Vec3, neck: Vec3) -> Self {
        let m = &l.mesh;
        let mut out = [[0.0f32; Self::N]; Rim::N];
        let face = |p: &&pack::Part| p.sheet == Sheet::Head && p.region == Region::Face;
        for t in m
            .parts
            .iter()
            .filter(face)
            .flat_map(|p| p.indices.as_chunks::<3>().0)
        {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]) + shift);
            for i in 0..=4 {
                for j in 0..=4 - i {
                    let (u, v) = (i as f32 / 4.0, j as f32 / 4.0);
                    let p = a + (b - a) * u + (c - a) * v;
                    if p.z > neck.z - 0.16 && Self::step(p, neck) < Self::N {
                        let r = &mut out[Rim::sector(p, neck)][Self::step(p, neck)];
                        *r = r.max(p.truncate().distance(neck.truncate()));
                    }
                }
            }
        }
        for side in &mut out {
            let known = *side;
            for (k, r) in side.iter_mut().enumerate() {
                let near = (0..Self::N).filter(|&i| known[i] > 0.0);
                *r = near
                    .min_by_key(|i| i.abs_diff(k))
                    .map_or(f32::MAX, |i| known[i]);
            }
        }
        Self(out)
    }

    /// Moves the top of the body's neck, which ends in a rough edge, inside.
    fn hide(&self, p: Vec3, neck: Vec3) -> Vec3 {
        let much = smoothstep(0.035, 0.06, p.z - neck.z);
        let out = (p - neck).truncate();
        let most = self.0[Rim::sector(p, neck)][Self::step(p, neck).min(Self::N - 1)] - 0.004;
        let over = (out.length() - most).max(0.0) * much;
        p - (out.normalize_or_zero() * over).extend(0.0)
    }
}

fn linear(c: [u8; 3]) -> [f32; 3] {
    rtd_render::srgb(u32::from_be_bytes([0, c[0], c[1], c[2]]))
}

/// Skin of a Monk Skin Tone, as photographed on the library's people.
fn skin(tone: u8) -> [f32; 3] {
    linear(
        [
            [221, 170, 146],
            [211, 152, 125],
            [205, 146, 118],
            [198, 143, 111],
            [180, 127, 95],
            [162, 111, 81],
            [144, 97, 71],
            [126, 84, 63],
            [110, 73, 56],
            [88, 59, 47],
        ][usize::from(tone.clamp(1, 10)) - 1],
    )
}

fn luminance(c: [f32; 3]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// The color of the largest part in a region, as photographed.
fn photographed(l: &Loaded, region: Region) -> Option<[f32; 3]> {
    let of = l.mesh.parts.iter().filter(|p| p.region == region);
    of.max_by_key(|p| p.indices.len()).map(|p| p.color)
}

fn dye(
    a: &Appearance,
    body: (&Avatar, &Loaded),
    head: &Avatar,
    coat: Option<Coat>,
    r: &mut Pcg32,
) -> [[f32; 3]; 7] {
    let (avatar, loaded) = body;
    let seen = |region| photographed(loaded, region);
    let about = &avatar.about;
    let dress = outfit::Dress::choose(a);
    let mut colors = dress.colors;
    let near = head.about.tone.abs_diff(a.look.skin_tone);
    let own = if near < 2 { 0.5 } else { 0.0 };
    let tone = skin(a.look.skin_tone);
    colors[0] = std::array::from_fn(|k| lerp(tone[k], head.skin[k], own));
    let hair = outfit::hair_color(a);
    let gap = (luminance(hair) / luminance(head.hair).max(0.002))
        .ln()
        .abs();
    // Brown would tint gray hair.
    let plain = matches!(
        a.look.hair_color,
        HairColor::Dyed(_) | HairColor::Gray | HairColor::White
    );
    if gap < 0.7 && !plain && head.hair != [0.0; 3] {
        colors[1] = std::array::from_fn(|k| lerp(hair[k], head.hair[k], 0.6));
    }
    let fixed = |s: &str| s == "fixed" || s.is_empty();
    if fixed(&about.top) {
        colors[2] = seen(Region::Top).unwrap_or(colors[2]);
    }
    if fixed(&about.bottom) {
        colors[3] = seen(Region::Bottom).unwrap_or(colors[3]);
    }
    let formal = matches!(a.look.outfit, Outfit::Suit | Outfit::Security)
        || a.look.outfit == Outfit::Office && about.outfits.iter().any(|o| o == "Suit");
    if (formal || coat == Some(Coat::Overcoat)) && a.clothes == Clothes::Everyday {
        let suit = *[
            [30, 34, 46],
            [44, 46, 50],
            [24, 24, 27],
            [72, 74, 80],
            [58, 48, 42],
            [36, 46, 66],
        ]
        .get(r.random_range(0..6usize))
        .unwrap();
        colors[2] = linear(suit);
        if coat != Some(Coat::Overcoat) {
            colors[3] = colors[2];
        }
    }
    if let Some(c) = seen(Region::Bottom)
        && c[2] > c[0] * 1.35
        && !formal
        && a.clothes == Clothes::Everyday
        && a.look.outfit != Outfit::Scrubs
    {
        // Denim comes in few colors.
        let goal = luminance(colors[3]);
        let denim = [
            [36, 46, 68],
            [54, 70, 98],
            [84, 104, 134],
            [120, 138, 162],
            [38, 38, 42],
        ]
        .map(linear);
        let off = |c: &[f32; 3]| (luminance(*c) / goal).ln().abs();
        colors[3] = denim
            .into_iter()
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .unwrap();
    }
    if a.look.outfit == Outfit::Scrubs {
        let c = *[
            [38, 62, 98],
            [52, 116, 124],
            [70, 98, 140],
            [96, 40, 60],
            [60, 64, 70],
        ]
        .get(r.random_range(0..5usize))
        .unwrap();
        colors[2] = linear(c);
        colors[3] = colors[2];
    }
    if matches!(a.shoes, Shoes::WinterBoots) {
        colors[5] = linear([[38, 36, 36], [84, 62, 44], [60, 60, 64]][r.random_range(0..3usize)]);
    } else if r.random_bool(0.65) {
        colors[5] = seen(Region::Shoes).unwrap_or(colors[5]);
    }
    if r.random_bool(0.7) || about.outfits.iter().any(|o| o == "Suit" || o == "Overcoat") {
        colors[6] = seen(Region::Inner).unwrap_or(colors[6]);
    }
    if a.clothes != Clothes::Everyday {
        colors[2..4].copy_from_slice(&dress.colors[2..4]);
    }
    if let Some(coat) = coat
        && a.clothes != Clothes::Operator
    {
        colors[2] = coat.color(a, r);
    }
    match a.shoes {
        Shoes::SkiBoots => {
            let all = [[34, 36, 40], [190, 192, 194], [44, 74, 110], [150, 44, 40]];
            colors[5] = linear(all[r.random_range(0..4usize)]);
        }
        Shoes::SnowboardBoots => {
            let all = [[34, 34, 36], [70, 66, 60], [96, 98, 100]];
            colors[5] = linear(all[r.random_range(0..3usize)]);
        }
        _ => {}
    }
    colors.map(|c| c.map(|x| x.clamp(0.0, 1.0)))
}

fn far_color(
    l: &Loaded,
    part: &pack::Part,
    uv: [f32; 2],
    colors: &[[f32; 3]; 7],
    scarf: bool,
) -> [u8; 3] {
    let texel = l.thumbs.get(&part.sheet).map_or([1.0; 4], |t| t.at(uv));
    let gear = matches!(part.sheet, Sheet::Gear(_));
    let k = if gear { 1.0 } else { 1.0 / pack::MEAN };
    let of = |s: Option<u8>| s.map_or([1.0; 3], |s| colors[usize::from(s) - 1]);
    let first = of(if scarf {
        Some(slot::ACCENT)
    } else {
        slot_of(part.region)
    });
    let bare = part.region == Region::Face || part.skin && part.sheet == Sheet::Body;
    let second = of(bare.then_some(slot::SKIN));
    let mix = match part.region {
        Region::Cards | Region::Skin | Region::Gear | Region::Eyes | Region::Mouth => 1.0,
        _ => texel[3],
    };
    std::array::from_fn(|c| {
        let tint = lerp(second[c], first[c], mix);
        ((texel[c] * k * tint).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
    })
}

/// Copies parts of an avatar into a person's meshes.
struct Copy<'a> {
    build: &'a Build,
    colors: &'a [[f32; 3]; 7],
    far: MaterialId,
    /// Turns hands into gloves of an sRGB color.
    gloves: Option<(MaterialId, [u8; 3])>,
    /// Material of the trousers, for the shafts of boots which others
    /// replace.
    trousers: Option<(MaterialId, [u8; 3])>,
}

/// The normal of a card of hair at `p` from the middle of the head.  Cards
/// which stand on edge would show as dark lines, so they take the light of the
/// hair around them.
fn fluff(normal: Vec3, p: Vec3) -> Vec3 {
    let out = p.with_z(p.z.max(0.0)).normalize_or(Vec3::Z);
    let flat = normal.dot(out);
    (normal * flat + out * (1.0 - flat.abs())).normalize_or(out)
}

impl Copy<'_> {
    /// Adds the triangles which `keep` accepts, by their corners as modeled.
    /// `shape` moves points as modeled.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &self,
        (near, far): (&mut Mesh, &mut Mesh),
        l: &Loaded,
        keep: impl Fn(&pack::Part, [Vec3; 3], [Vec2; 3]) -> bool,
        shape: impl Fn(&pack::Part, Vec3, Vec3, [f32; 2]) -> Vec3,
        shift: Vec3,
        scarf: bool,
        morph: bool,
    ) {
        let m = &l.mesh;
        let eyes = [Bone::EyeL, Bone::EyeR].map(|b| self.build.from[b as usize] - shift);
        let middle = (eyes[0] + eyes[1]) * 0.5 + Vec3::new(-0.085, 0.0, 0.02);
        let mut map = FxHashMap::<(u32, bool, bool), u32>::default();
        let start = near.vertices.len();
        let mut from = Vec::new();
        for (part, &material) in m.parts.iter().zip(&l.materials) {
            for t in part.indices.as_chunks::<3>().0 {
                let p = t.map(|i| Vec3::from(m.positions[i as usize]));
                if !keep(part, p, t.map(|i| m.uvs[i as usize].into())) {
                    continue;
                }
                let lash = part.region == Region::Cards
                    && p.iter()
                        .all(|p| eyes.iter().any(|e| p.distance(*e) < 0.030));
                let on_hand = |i: &u32| {
                    let (j, w) = (m.joints[*i as usize], m.weights[*i as usize]);
                    let hand = |j: u8| {
                        let j = usize::from(j);
                        j >= Bone::ClavicleL as usize && (5..21).contains(&((j - 10) % 25))
                    };
                    (0..4)
                        .filter(|&k| hand(j[k]))
                        .map(|k| u32::from(w[k]))
                        .sum::<u32>()
                        > 90
                };
                let glove = self
                    .gloves
                    .filter(|_| part.region == Region::Skin && t.iter().all(on_hand));
                let shaft = self
                    .trousers
                    .filter(|_| part.region == Region::Inner && p.iter().all(|p| p.z < 0.58));
                let ids = t.map(|i| {
                    *map.entry((i, lash, glove.is_some() || shaft.is_some()))
                        .or_insert_with(|| {
                            let k = i as usize;
                            let normal = Vec3::from(m.normals[k]);
                            let normal = if part.region == Region::Cards && !lash {
                                fluff(normal, Vec3::from(m.positions[k]) - middle)
                            } else {
                                normal
                            };
                            let p = shape(part, m.positions[k].into(), normal, m.uvs[k]) + shift;
                            let (joints, weights) = (m.joints[k], m.weights[k]);
                            let p = if glove.is_some() {
                                p + normal * 0.0032
                            } else {
                                p
                            };
                            let v = Vertex {
                                pos: self.build.apply(p, joints, weights),
                                normal: self.build.normal(normal, joints, weights),
                                uv: if shaft.is_some() {
                                    Vec2::new(p.x + p.y, p.z) / 0.3
                                } else {
                                    Vec2::from(m.uvs[k]) * if glove.is_some() { 5.0 } else { 1.0 }
                                },
                                color: glove.map_or([255; 4], |(_, [r, g, b])| [r, g, b, 255]),
                                sky: if part.region == Region::Mouth {
                                    60
                                } else {
                                    255
                                },
                                joints,
                                weights,
                            };
                            from.push(i);
                            far.push(v.tint(if lash {
                                [30, 24, 22]
                            } else if let Some((_, c)) = glove {
                                c
                            } else if let Some((_, c)) = shaft {
                                c
                            } else {
                                far_color(l, part, m.uvs[k], self.colors, scarf)
                            }));
                            near.push(v)
                        })
                });
                near.triangles(
                    glove
                        .map(|g| g.0)
                        .or(shaft.map(|s| s.0))
                        .unwrap_or(if lash { l.lashes } else { material }),
                    ids,
                );
                if !lash {
                    far.triangles(self.far, ids);
                }
            }
        }
        if morph {
            assert_eq!(start, 0, "morphs cover the first vertices");
            let head = self.build.scale[Bone::Head as usize];
            near.morphs = m
                .morphs
                .iter()
                .map(|shifts| {
                    let mut all = vec![(Vec3::ZERO, Vec3::ZERO); m.positions.len()];
                    for s in shifts {
                        all[s.vertex as usize] = (head * Vec3::from(s.offset), s.normal.into());
                    }
                    from.iter().map(|&i| all[i as usize]).collect()
                })
                .collect();
        }
    }
}

/// Fits photographed parts to `a`.
pub(crate) fn fit(lib: &Library, a: &Appearance, m: &Materials) -> Result<Fitted> {
    let list = lib.avatars();
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0xa7a7);
    let coat = Coat::choose(a, &mut r);
    let b = body(list, a, coat, &mut r).context("no body suits")?;
    let h = head(list, a, &mut r, b);
    tracing::debug!("body {b}, head {h}, for {}", a.look.seed);
    let years = match a.age.saturating_sub(list[h].about.age.max(38)) {
        _ if a.age < 54 => Years::Same,
        0..8 => Years::Same,
        8..24 => Years::Older,
        _ => Years::Oldest,
    };
    let same = Years::Same;
    // The uniform's jacket.
    let striped = a.clothes == Clothes::Operator && coat == Some(Coat::Parka);
    let (one, two) = rayon::join(
        || lib.load((b, same, striped)),
        || lib.load((h, years, false)),
    );
    let (torso, face) = (one?, two?);
    let colors = dye(a, (&list[b], &torso), &list[h], coat, &mut r);

    let mut z = {
        let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0xface);
        move || r.sample::<f32, _>(StandardNormal).clamp(-2.0, 2.0)
    };
    let mut build = Build::new(&list[b], a, &mut z);
    let features = Features::new(&list[h], a, &mut z);
    // Shoes stand on the floor.
    let mut low = f32::MAX;
    for part in torso
        .mesh
        .parts
        .iter()
        .filter(|p| p.region == Region::Shoes)
    {
        for &i in &part.indices {
            let i = i as usize;
            let m = &torso.mesh;
            low = low.min(
                build
                    .apply(m.positions[i].into(), m.joints[i], m.weights[i])
                    .z,
            );
        }
    }
    for p in &mut build.to {
        p.z -= low;
    }

    let joint = |v: &Avatar, b: Bone| Vec3::from(v.joints[b as usize]);
    let shift = joint(&list[b], Bone::Head) - joint(&list[h], Bone::Head);
    let rim = Rim::new(&torso, &list[b]);
    let neck = joint(&list[b], Bone::Neck1);
    let collar = rim.as_ref().filter(|_| b != h);
    let collar = collar.map(|r| Collar::new(r, &torso, neck));
    let end = Rim::new(&face, &list[h]).filter(|_| b != h);
    let nape = joint(&list[h], Bone::Neck1);
    // Turtlenecks cover the neck that others leave bare.
    let turtleneck = {
        let mesh = &torso.mesh;
        let inner = mesh.parts.iter().filter(|p| p.region == Region::Inner);
        let mut points = inner
            .flat_map(|p| &p.indices)
            .map(|&i| mesh.positions[i as usize]);
        points.any(|p| {
            p[2] > neck.z + 0.045 && Vec3::from(p).truncate().distance(neck.truncate()) < 0.10
        })
    };
    let hidden = if turtleneck { 0.010 } else { 0.060 };
    let gloves = a.look.warmth > 0.80 && (r.random_bool(0.6) || a.age < TODDLER)
        || a.clothes == Clothes::Ski && a.look.warmth > 0.6;
    let barefoot = matches!(
        a.shoes,
        Shoes::SkiBoots | Shoes::SnowboardBoots | Shoes::WinterBoots
    ) && torso.mesh.parts.iter().any(|p| p.region == Region::Bottom);
    let material_of = |region: Region| {
        let parts = torso.mesh.parts.iter().zip(&torso.materials);
        let of = parts.filter(|(p, _)| p.region == region && p.sheet == Sheet::Body);
        of.max_by_key(|(p, _)| p.indices.len()).map(|(_, m)| *m)
    };
    let copy = Copy {
        build: &build,
        colors: &colors,
        far: m.far,
        gloves: (gloves && !list[b].about.gloves).then(|| {
            let all = if a.age < TODDLER {
                [
                    [150, 42, 46],
                    [44, 74, 128],
                    [72, 74, 82],
                    [184, 142, 58],
                    [96, 66, 122],
                ]
            } else {
                [
                    [30, 30, 32],
                    [42, 42, 46],
                    [70, 52, 40],
                    [48, 54, 66],
                    [84, 84, 86],
                ]
            };
            (m.fabric(Fabric::Leather), all[r.random_range(0..5usize)])
        }),
        trousers: barefoot.then(|| {
            let denim = colors[3][2] > colors[3][0] * 1.35;
            let fabric = if denim { Fabric::Denim } else { Fabric::Jersey };
            let c = colors[3].map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            (m.cloth(slot::BOTTOM, fabric), c)
        }),
    };
    let scarf = |k: usize| list[k].about.wears == "Hijab";
    let (mut near_head, mut far_head) = (Mesh::default(), Mesh::default());
    copy.add(
        (&mut near_head, &mut far_head),
        &face,
        |part, p, uv| {
            if !matches!(part.sheet, Sheet::Head | Sheet::Cards) {
                return b == h && part.sheet != Sheet::Body && worn(&list[b], part, a);
            }
            if b == h || part.region != Region::Face {
                return true;
            }
            // The collar hides skin, but hair hangs over the collar.
            uv.iter().any(|uv| hairy(&face, uv.to_array()))
                || rim.as_ref().is_none_or(|rim| {
                    p.iter().any(|&p| {
                        let p = p + shift;
                        p.z > rim.0[Rim::sector(p, neck)] - hidden
                    })
                })
        },
        |part, p, n, uv| {
            let below = rim.as_ref().filter(|_| b != h).map_or(0.0, |rim| {
                let p = p + shift;
                rim.0[Rim::sector(p, neck)] - p.z
            });
            let q = p;
            let p = features.apply(p);
            let skin = !hairy(&face, uv) && q.x > nape.x - NECK;
            if part.region == Region::Face && skin {
                // Another body's collar may lie closer, and the head's skin ends
                // inside the neck of the body.
                let above = end
                    .as_ref()
                    .map_or(1.0, |e| q.z - e.0[Rim::sector(q, nape)]);
                let deep = 0.022 * smoothstep(0.0, 0.035, below);
                let inside = collar
                    .as_ref()
                    .map_or(Vec3::ZERO, |c| c.tuck(q + shift, neck));
                // Normals of a rolled edge may face the neck, and would push the
                // skin out.
                let out = (q + shift - neck).truncate().normalize_or_zero();
                let n = n - (out * n.truncate().dot(out).min(0.0)).extend(0.0);
                p + inside - n * deep.max(0.016 * smoothstep(0.035, 0.0, above))
            } else if part.region == Region::Mouth {
                // Lips drawn tight would let the teeth through.
                p * Vec3::new(1.0, 0.90, 1.0) - Vec3::X * 0.004
            } else {
                p
            }
        },
        shift,
        scarf(h),
        true,
    );
    // The neck, the skin or shirt below, and the clothes move apart, except where
    // they are sewn together.
    let bits = |p: Vec3| p.to_array().map(f32::to_bits);
    let mut seams = FxHashMap::<[u32; 3], Vec3>::default();
    for inner in [false, true] {
        let m = &torso.mesh;
        let near = |p: &&pack::Part| p.sheet == Sheet::Body || b == h && p.sheet == Sheet::Head;
        let parts = m.parts.iter().filter(near);
        let parts = parts.filter(|p| (p.region == Region::Inner) == inner);
        for i in parts.flat_map(|p| &p.indices).map(|&i| i as usize) {
            let n = if inner {
                Vec3::from(m.normals[i])
            } else {
                Vec3::ZERO
            };
            seams.entry(bits(m.positions[i].into())).or_insert(n);
        }
    }
    let stem = Stem::new(&face, shift, neck);
    let (mut near_body, mut far_body) = (Mesh::default(), Mesh::default());
    copy.add(
        (&mut near_body, &mut far_body),
        &torso,
        |part, p, uv| match part.sheet {
            Sheet::Body => !(barefoot && part.region == Region::Shoes),
            // The body's neck shows below the end of the other head's, but
            // no ponytail.
            Sheet::Head => {
                b != h
                    && !turtleneck
                    && part.region == Region::Face
                    && p.iter()
                        .all(|p| p.z < neck.z + 0.075 && p.x > neck.x - NECK)
                    && !uv.iter().all(|uv| hairy(&torso, uv.to_array()))
            }
            Sheet::Cards => false,
            Sheet::Gear(_) => b != h && worn(&list[b], part, a),
        },
        |part, p, n, _| {
            let seam = seams.get(&bits(p));
            let p = if part.sheet == Sheet::Head {
                stem.hide(p, neck)
            } else {
                p
            };
            if part.sheet == Sheet::Head && seam.is_none() {
                p - n * lerp(0.0008, 0.008, smoothstep(neck.z - 0.05, neck.z + 0.05, p.z))
            } else if (part.sheet == Sheet::Head || part.region == Region::Inner) && !turtleneck {
                // Necks move more than the collars around them.
                let n = seam.copied().unwrap_or(n);
                p - n * 0.007 * smoothstep(neck.z - 0.12, neck.z - 0.04, p.z)
            } else {
                p
            }
        },
        Vec3::ZERO,
        scarf(b),
        false,
    );
    let sewn = coat.and_then(|coat| {
        let cloth = |id: MaterialId| {
            let part = torso.materials.iter().position(|m| *m == id);
            match part.map(|k| torso.mesh.parts[k].region) {
                Some(Region::Top) => Cloth::Top,
                Some(Region::Inner) => Cloth::Inner,
                _ => Cloth::Other,
            }
        };
        let own = material_of(Region::Top).filter(|_| {
            let about = &list[b].about;
            about.top == "solid" && about.outfits.iter().any(|o| o == "Outdoor")
        });
        coat.sew(
            &mut near_body,
            &mut far_body,
            &build.to,
            m,
            colors[2],
            own,
            cloth,
        )
    });
    let skull = {
        let m = &face.mesh;
        let mut used: Vec<u32> = m
            .parts
            .iter()
            .filter(|p| p.region == Region::Face)
            .flat_map(|p| p.indices.iter().copied())
            .collect();
        used.sort_unstable();
        used.dedup();
        used.into_iter()
            .map(|i| {
                let i = i as usize;
                let p = features.apply(m.positions[i].into()) + shift;
                build.apply(p, m.joints[i], m.weights[i])
            })
            .collect()
    };
    let helmet = torso.mesh.parts.iter().any(|p| p.material == "helmet");
    let helmet = helmet && a.look.headwear == Headwear::HardHat;
    let hatted = !list[h].about.wears.is_empty() || helmet;
    let sole = if barefoot { shoes::sole(a.shoes) } else { 0.0 };
    let mut skeleton = Skeleton::new(&build.to, sole);
    skeleton.measure(near_body.vertices.iter().map(|v| v.pos));
    Ok(Fitted {
        skeleton,
        head: near_head,
        body: near_body,
        far: [far_head, far_body],
        colors,
        parts: vec![torso, face],
        skull,
        hatted,
        helmet,
        barefoot,
        seed: r.random(),
        coat,
        sewn,
    })
}

/// Whether hair, e.g., a ponytail, covers a point of the head.
fn hairy(l: &Loaded, uv: [f32; 2]) -> bool {
    l.thumbs
        .get(&Sheet::Head)
        .is_some_and(|t| t.at(uv)[3] > 0.5)
}

/// Whether a loose piece of the avatar belongs on this person.
fn worn(v: &Avatar, part: &pack::Part, a: &Appearance) -> bool {
    match &*part.material {
        "helmet" => a.look.headwear == Headwear::HardHat,
        "hat" => v.about.whole,
        "tools" | "protection" => a.look.outfit == Outfit::HighVisibility,
        "stetoskop" => false,
        _ => false,
    }
}
