//! Denver's street, yard, and foothills trees, as shared meshes that follow
//! the season.

mod limbs;
pub mod mass;
pub mod undergrowth;

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, Vec4};
use rtd_render::{
    Image, Lod, Material, MaterialId, MeshData, MeshHandle, Shading, Surface, TextureId, Uploader,
};

use crate::kit::{Builder, Color, Rng, Skin, mix, rgb};
use crate::raster::{Canvas, Paint, picture};
use limbs::Skeleton;
use mass::{Baked, Pictures};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Honeylocust,
    Ash,
    Elm,
    Maple,
    Cottonwood,
    Crabapple,
    Spruce,
    AustrianPine,
    Ponderosa,
    DouglasFir,
}

impl Species {
    pub const ALL: [Species; 10] = [
        Species::Honeylocust,
        Species::Ash,
        Species::Elm,
        Species::Maple,
        Species::Cottonwood,
        Species::Crabapple,
        Species::Spruce,
        Species::AustrianPine,
        Species::Ponderosa,
        Species::DouglasFir,
    ];
    pub const CONIFERS: [Species; 4] = [
        Species::Spruce,
        Species::AustrianPine,
        Species::Ponderosa,
        Species::DouglasFir,
    ];

    pub fn evergreen(self) -> bool {
        Self::CONIFERS.contains(&self)
    }

    /// Whether crews raise the crowns over streets.
    fn raises(self) -> bool {
        !self.evergreen() && self != Self::Crabapple
    }

    /// Radius of the crown over the height.
    pub fn spread(self) -> f32 {
        self.habit().spread
    }

    /// Radius of the crown over the height, at a share `up` of the height.
    pub fn outline(self, up: f32) -> f32 {
        let h = self.habit();
        let t = (up - h.fork) / (1.0 - h.fork);
        if (0.0..=1.0).contains(&t) {
            h.spread * (h.profile)(t)
        } else {
            0.0
        }
    }

    /// Radius of the trunk over the height.
    pub fn girth(self) -> f32 {
        self.habit().girth
    }

    fn habit(self) -> Habit {
        use Species::*;
        let base = Habit {
            height: 12.0,
            fork: 0.2,
            droop: 0.75,
            open: None,
            spread: 0.42,
            profile: |t| (PI * t.powf(0.8)).sin().max(0.0).powf(0.55),
            girth: 0.016,
            rise: 0.35,
            card: 1.5,
            bark: [rgb(0xb0aeaa), rgb(0xbab6ae)],
        };
        match self {
            Honeylocust => Habit {
                spread: 0.46,
                rise: 0.2,
                bark: [rgb(0xa8a198), rgb(0xb4aa9c)],
                ..base
            },
            Ash => base,
            Elm => Habit {
                height: 14.0,
                fork: 0.24,
                profile: |t| (PI * (t * 0.86 + 0.1).powf(1.25)).sin().max(0.0).powf(0.6),
                rise: 0.55,
                bark: [rgb(0xaaa39a), rgb(0xb4ab9e)],
                ..base
            },
            Maple => Habit {
                fork: 0.16,
                spread: 0.36,
                profile: |t| (PI * (t * 0.94 + 0.05).powf(0.72)).sin().max(0.0).powf(0.6),
                ..base
            },
            Cottonwood => Habit {
                height: 20.0,
                fork: 0.16,
                spread: 0.4,
                girth: 0.026,
                rise: 0.5,
                card: 2.0,
                ..base
            },
            Crabapple => Habit {
                height: 5.0,
                fork: 0.2,
                spread: 0.52,
                girth: 0.026,
                rise: 0.15,
                card: 0.95,
                bark: [rgb(0x968c86), rgb(0xa49a94)],
                ..base
            },
            Spruce => Habit {
                height: 14.0,
                fork: 0.03,
                spread: 0.21,
                profile: |t| (1.0 - t).powf(0.85),
                girth: 0.014,
                rise: -0.22,
                bark: [rgb(0xa6968a), rgb(0xaf9e8e)],
                ..base
            },
            AustrianPine => Habit {
                height: 11.0,
                fork: 0.1,
                spread: 0.3,
                profile: |t| ((1.0 - t) * 1.25).min(1.0).powf(0.7) * (0.6 + 2.0 * t).min(1.0),
                girth: 0.014,
                rise: 0.18,
                bark: [rgb(0x8c857f), rgb(0xa08c78)],
                ..base
            },
            Ponderosa => Habit {
                height: 18.0,
                fork: 0.3,
                spread: 0.225,
                profile: |t| (PI * (t * 0.8 + 0.17)).sin().max(0.0).powf(0.8),
                girth: 0.015,
                rise: 0.08,
                bark: [rgb(0xb3a092), rgb(0xd49a7e)],
                ..base
            },
            DouglasFir => Habit {
                height: 17.0,
                fork: 0.07,
                spread: 0.165,
                profile: |t| ((1.0 - t) * 1.12).min(1.0).powf(0.75) * (0.72 + 1.6 * t).min(1.0),
                girth: 0.014,
                rise: -0.04,
                bark: [rgb(0x988e86), rgb(0xa09488)],
                ..base
            },
        }
    }

    /// Foliage on a day of the year, 1 to 366: how much there is, and the
    /// colors that mix through the crown.
    fn foliage(self, shape: usize, day: u32) -> Foliage {
        use Species::*;
        let f = |share: f32, a: u32, b: u32| Foliage {
            share,
            colors: [rgb(a), rgb(b)],
            fall: [rgb(a), rgb(b)],
            turned: 0.0,
        };
        match self {
            // Colorado's tree is the blue spruce.
            Spruce => return f(1.0, 0x708a85, 0x546a60),
            AustrianPine => return f(1.0, 0x586962, 0x65786b),
            Ponderosa => return f(1.0, 0x637464, 0x748271),
            DouglasFir => return f(1.0, 0x4f615b, 0x5d6e66),
            Crabapple if (108..132).contains(&day) => return f(1.0, 0xf2b9cc, 0xe58aac),
            _ => {}
        }
        // Trees of one kind differ in color, and in when they turn.
        let day = day + [0, 6, 12][shape % SHAPES];
        let ramp = |from: u32, to: u32| {
            ((day as f32 - from as f32) / (to as f32 - from as f32)).clamp(0.0, 1.0)
        };
        let gold = [0xb49a4c, 0xa68c42];
        let (green, fall, out, turn, drop) = match self {
            Honeylocust => ([0x7d8a4c, 0x6a7a40], [gold; 3], 137, 283, 317),
            Ash => (
                [0x566b3a, 0x4a5e34],
                [gold, [0x86564c, 0x744640], [0xa8894a, 0x86604a]],
                134,
                277,
                309,
            ),
            Elm => (
                [0x53673a, 0x5f713f],
                [[0x9f964e, 0x8c8646]; 3],
                121,
                295,
                327,
            ),
            Maple => (
                [0x506539, 0x455a32],
                [
                    [0x763437, 0x602b2e],
                    [0xa27c46, 0x8c683c],
                    [0xb0984c, 0xa0884a],
                ],
                127,
                289,
                321,
            ),
            Cottonwood => (
                [0x6a7a42, 0x5e723e],
                [[0xbc9e46, 0xac8f3e]; 3],
                131,
                291,
                323,
            ),
            _ => (
                [0x55673b, 0x4c5c36],
                [
                    [0x74483e, 0x8a6c46],
                    [0x683a3b, 0x784c44],
                    [0x9a8a4a, 0x86784a],
                ],
                125,
                289,
                321,
            ),
        };
        let spring = ramp(out - 16, out + 8);
        let young = rgb(0x98a35c);
        Foliage {
            // Leaves fall for weeks, and branches show long before the last.
            share: spring * (1.0 - ramp(drop - 34, drop + 8)),
            colors: green.map(|g| mix(young, rgb(g), ramp(out, out + 25))),
            fall: fall[shape % SHAPES].map(rgb),
            turned: ramp(turn, drop - 8),
        }
    }

    /// Leaves of a tree in town, picked by `k`, on a day of the year: the color,
    /// and how much there is, from 0 to 1.
    pub fn leaves(k: usize, day: u32) -> (Color, f32) {
        use Species::*;
        const TOWN: [Species; 5] = [Honeylocust, Ash, Elm, Maple, Cottonwood];
        let f = TOWN[k % TOWN.len()].foliage(k / TOWN.len(), day);
        (mix(f.colors[k % 2], f.fall[k % 2], f.turned), f.share)
    }

    fn sprig(self) -> Sprig {
        match self {
            Species::Honeylocust | Species::Ash => Sprig::Compound,
            Species::Spruce | Species::DouglasFir => Sprig::Spray,
            Species::AustrianPine | Species::Ponderosa => Sprig::Tuft,
            _ => Sprig::Broad,
        }
    }
}

struct Foliage {
    share: f32,
    colors: [Color; 2],
    fall: [Color; 2],
    /// Share of the way from the summer colors to those of fall.
    turned: f32,
}

struct Habit {
    /// Meters, before each tree is scaled.
    height: f32,
    /// Share of the height below the crown.
    fork: f32,
    /// How low shoots hang, as a share of the height of the crown's bottom.
    droop: f32,
    /// Share of the height below which no branch grows toward +x.
    open: Option<f32>,
    /// Crown radius over height.
    spread: f32,
    /// Relative crown radius from the crown's bottom to the top.
    profile: fn(f32) -> f32,
    /// Trunk radius over height.
    girth: f32,
    /// How steeply side branches climb.
    rise: f32,
    /// Meters from the foot to the tip of a twig's card.
    card: f32,
    /// Old bark at the foot, and young bark at the tips.
    bark: [Color; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Sprig {
    /// Four twigs with single leaves.
    Broad,
    /// Four twigs with leaflets in rows.
    Compound,
    /// Four twigs without leaves.
    Bare,
    Feathery,
    Spray,
    Tuft,
}

/// Corners of a picture on a card, or of one of four pictures.
type Cell = [Vec2; 2];
/// Meters above the ground where a trunk begins to widen toward the roots.
const FLARE: f32 = 0.4;
const WHOLE: Cell = [Vec2::ZERO, Vec2::ONE];

fn quarter(i: usize) -> Cell {
    let at = Vec2::new((i % 2) as f32, (i / 2 % 2) as f32) * 0.5;
    [at + 0.002, at + 0.498]
}

/// Four different twigs, which grow from the bottom edges of the quarters.
fn twigs(kind: Sprig) -> Image {
    const SIDE: f32 = 512.0;
    let mut c = Canvas::new(1024, 1024);
    let mut r = Rng::new(kind as u64 + 31);
    for i in 0..4 {
        let origin = Vec2::new((i % 2) as f32, (i / 2) as f32) * SIDE;
        twig(&mut c, &mut r, origin, SIDE, kind);
    }
    c.finish()
}

fn twig(c: &mut Canvas, r: &mut Rng, origin: Vec2, side: f32, kind: Sprig) {
    let turn = |a: f32| Vec2::new(a.cos(), a.sin());
    // Shoots leave at sharp angles, on alternate sides, and shorten toward the
    // tip.
    struct Shoot {
        from: Vec2,
        angle: f32,
        len: f32,
        width: f32,
        level: u8,
    }
    let fits = |p: Vec2| {
        let q = (p - origin) / side;
        q.x > 0.03 && q.x < 0.97 && q.y > 0.03
    };
    let mut stack = vec![Shoot {
        from: origin + Vec2::new(side * 0.5, side),
        angle: -PI / 2.0 + r.range(-0.12, 0.12),
        len: side * r.range(0.8, 0.94),
        width: 5.5,
        level: 0,
    }];
    let mut leaves: Vec<(Vec2, f32)> = Vec::new();
    let curl = r.range(-0.35, 0.35);
    let bare = kind == Sprig::Bare;
    let often = match kind {
        Sprig::Bare => 0.86,
        Sprig::Compound => 0.4,
        _ => 0.55,
    };
    while let Some(s) = stack.pop() {
        let steps = ((s.len / 22.0) as usize).max(3);
        let (mut p, mut a) = (s.from, s.angle);
        let mut hand = if r.chance(0.5) { 1.0 } else { -1.0 };
        let tone = r.range(0.62, 1.0);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            a += r.range(-0.13, 0.13) + curl / steps as f32
                // Tips turn up to the light.
                + (-PI / 2.0 - a) * 0.03 * s.level as f32;
            let q = p + turn(a) * s.len / steps as f32;
            if !fits(q) {
                break;
            }
            let w = |t: f32| (s.width * (1.0 - 0.72 * t)).max(1.7);
            c.stroke(p, q, w(t), w(t + 1.0 / steps as f32), [tone; 3]);
            let first = if s.level == 0 { 0.14 } else { 0.2 };
            if s.level < 2 && t > first && r.chance(often) {
                hand = -hand;
                let reach = match s.level {
                    0 if bare => 0.62,
                    0 => 0.74,
                    _ => 0.5,
                };
                stack.push(Shoot {
                    from: q,
                    angle: a + hand * r.range(0.45, 0.85),
                    len: s.len * reach * (1.08 - t) * r.range(0.55, 1.1),
                    width: w(t) * 0.62,
                    level: s.level + 1,
                });
            }
            if s.level > 0 || t > 0.5 {
                leaves.push((q, a));
            }
            p = q;
        }
    }
    if bare {
        return;
    }
    let gray = |r: &mut Rng, v: f32| [v * r.range(0.92, 1.08), v, v * r.range(0.78, 0.94)];
    let gaps = if kind == Sprig::Broad { 0.48 } else { 0.74 };
    for (at, a) in leaves {
        for hand in [-1.0f32, 1.0] {
            // Gaps let the sky through.
            if r.chance(gaps) {
                continue;
            }
            // Leaves face different ways, and so differ in brightness.
            let shade = r.range(0.3, 0.95);
            let dir = turn(a + hand * r.range(0.35, 1.25));
            if kind == Sprig::Broad {
                let len = r.range(20.0, 32.0);
                let color = gray(r, shade);
                c.leaf(at, dir, Vec2::new(len, len * r.range(0.4, 0.66)), color);
                continue;
            }
            let len = r.range(38.0, 58.0);
            c.stroke(at, at + dir * len, 1.4, 0.9, [0.3, 0.32, 0.18]);
            for j in 1..=6 {
                let p = at + dir * len * j as f32 / 6.0;
                for side in [-1.0, 1.0] {
                    let d = (dir * 0.6 + dir.perp() * side).normalize();
                    let color = gray(r, shade * 0.9);
                    c.leaf(p, d, Vec2::new(12.5, 5.6), color);
                }
            }
        }
    }
}

/// Foliage on a card.  Bright, since vertex colors tint the result.
fn sprig(kind: Sprig) -> Image {
    if matches!(kind, Sprig::Broad | Sprig::Compound | Sprig::Bare) {
        return twigs(kind);
    }
    // Needles are finer than leaves, on cards several meters long.
    let size = if kind == Sprig::Feathery { 256 } else { 512 };
    let n = size as f32;
    let mut c = Canvas::new(size, size);
    let mut r = Rng::new(kind as u64 + 11);
    let gray = |r: &mut Rng, lo: f32, hi: f32| {
        let v = r.range(lo, hi);
        [v * r.range(0.92, 1.08), v, v * r.range(0.8, 0.95)]
    };
    let wood = [0.2, 0.15, 0.1];
    let turn = |a: f32| Vec2::new(a.cos(), a.sin());
    match kind {
        Sprig::Feathery => {
            let mid = Vec2::splat(n / 2.0);
            // Small clusters with gaps between, or a card seen from afar turns
            // into one large leaf.
            let mut clusters: Vec<Vec2> = Vec::new();
            let mut tries = 0;
            while clusters.len() < 30 && tries < 4000 {
                tries += 1;
                let q = turn(r.range(0.0, TAU)) * r.unit().sqrt() * n * 0.4;
                if clusters.iter().all(|c| c.distance(q) > n * 0.115) {
                    clusters.push(q);
                }
            }
            for q in &clusters {
                c.stroke(mid + *q * 0.15, mid + *q * 0.9, 1.3, 0.7, wood);
            }
            for q in &clusters {
                // Whole clusters catch the light, or miss it.
                let shade = 0.36 + 0.42 * r.unit();
                let small = r.range(0.7, 1.15);
                for _ in 0..3 {
                    let away = turn(r.range(0.0, TAU)) * r.unit().sqrt() * n * 0.068 * small;
                    let out = away.normalize_or(Vec2::X);
                    let dir = turn(out.y.atan2(out.x) + r.range(-1.2, 1.2));
                    let len = r.range(20.0, 30.0);
                    let root = mid + *q + away - dir * len / 2.0;
                    c.stroke(root, root + dir * len, 0.9, 0.5, wood);
                    for j in 0..8 {
                        let p = root + dir * len * (j as f32 + 0.5) / 8.0;
                        for side in [-1.0, 1.0] {
                            let d = (dir * 0.35 + dir.perp() * side).normalize();
                            let color = gray(&mut r, shade, shade + 0.22);
                            c.leaf(p, d, Vec2::new(6.0, 3.0), color);
                        }
                    }
                }
            }
        }
        Sprig::Spray => {
            // Branch from the bottom center.  Twigs like bottle brushes leave
            // each side branch.
            struct Twig {
                root: Vec2,
                angle: f32,
                len: f32,
                order: usize,
                /// From 0 at the trunk to 1 at the tip of the branch.
                out: f32,
            }
            let mut twigs = vec![Twig {
                root: Vec2::new(n / 2.0, n),
                angle: -PI / 2.0,
                len: n * 0.95,
                order: 0,
                out: 0.0,
            }];
            let mut next = 0;
            while next < twigs.len() {
                let Twig {
                    root,
                    angle,
                    len,
                    order,
                    out,
                } = twigs[next];
                next += 1;
                c.stroke(
                    root,
                    root + turn(angle) * len * 0.95,
                    [6.0, 3.0, 2.0][order],
                    1.2,
                    wood,
                );
                if order == 2 {
                    continue;
                }
                let count = (len / (n * [0.036, 0.028][order])) as usize;
                for i in 1..count {
                    let t = (i as f32 + r.range(-0.4, 0.4)) / count as f32;
                    if order == 0 && t < 0.1 {
                        continue;
                    }
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    twigs.push(Twig {
                        root: root + turn(angle) * len * t,
                        angle: angle + side * r.range(0.45, 1.05),
                        len: if order == 0 {
                            n * (0.05 + 0.5 * (1.0 - t).powf(0.75)) * r.range(0.6, 1.08)
                        } else {
                            (len * 0.4 * (1.0 - t) + n * 0.025) * r.range(0.4, 1.25)
                        },
                        order: order + 1,
                        out: if order == 0 { t } else { (out + t) / 2.0 },
                    });
                }
            }
            twigs.sort_by_cached_key(|_| r.bits());
            let count = twigs.len() as f32;
            for (i, w) in twigs.iter().enumerate() {
                let steps = ((w.len / 2.4) as usize).max(3);
                // Dark twigs lie behind bright ones.
                let tone = (0.5 + 0.7 * i as f32 / count) * r.range(0.8, 1.15);
                for k in 0..=steps {
                    let t = k as f32 / steps as f32;
                    if w.order == 0 && t < 0.2 {
                        continue;
                    }
                    let q = w.root + turn(w.angle) * w.len * t;
                    // The last year's growth is pale.
                    let young = (1.0 - (1.0 - t) * w.len / 34.0).max(0.0);
                    let light = (0.2 + 0.22 * w.out + 0.56 * young) * tone;
                    for side in [-1.0, 1.0] {
                        let e = turn(w.angle + side * r.range(0.4, 1.0));
                        let color = gray(&mut r, light, light + 0.16);
                        c.stroke(q, q + e * r.range(3.4, 5.6), 1.5, 0.8, color);
                    }
                }
            }
        }
        Sprig::Tuft => {
            // Bough from the bottom center.  Long needles stand in round tufts
            // at the ends of the twigs, with sky between.
            let stem =
                |t: f32| Vec2::new(n * (0.5 + 0.014 * (t * 7.0).sin()), n * (1.0 - 0.84 * t));
            for i in 0..12 {
                let [a, b] = [i, i + 1].map(|i| i as f32 / 12.0);
                c.stroke(stem(a), stem(b), 9.0 - 6.0 * a, 9.0 - 6.0 * b, wood);
            }
            let mut ends = vec![(stem(1.0), -PI / 2.0)];
            for i in 0..15 {
                let t = 0.12 + 0.8 * i as f32 / 15.0;
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let mut a = -PI / 2.0 + side * r.range(0.75, 1.25);
                let step = n * r.range(0.26, 0.44) * (1.0 - 0.5 * t) / 6.0;
                let mut p = stem(t);
                // Limbs are bare at the root, and curve toward the light.
                for k in 0..6 {
                    let to = p + turn(a) * step;
                    let wide = 4.2 - 0.5 * k as f32;
                    c.stroke(p, to, wide, wide - 0.5, wood);
                    p = to;
                    a -= side * r.range(0.0, 0.13);
                    if k >= 2 {
                        let side = if k % 2 == 0 { -side } else { side };
                        let b = a + side * r.range(0.6, 1.1);
                        let to = p + turn(b) * n * r.range(0.035, 0.085);
                        c.stroke(p, to, 2.4, 1.6, wood);
                        ends.push((to, b));
                    }
                }
                ends.push((p, a));
            }
            ends.sort_by_cached_key(|_| r.bits());
            let count = ends.len() as f32;
            for (i, (at, a)) in ends.into_iter().enumerate() {
                // Dark tufts lie behind bright ones.
                let shade = (0.35 + 0.75 * i as f32 / count) * r.range(0.8, 1.1);
                let size = r.range(0.85, 1.35);
                for _ in 0..40 {
                    // Mostly forward.  Thick needles would fill the tuft.
                    let aside = r.unit() + r.unit() - 1.0;
                    let start = at - turn(a) * r.range(0.0, 16.0);
                    let len = r.range(17.0, 27.0) * size * (1.0 - 0.25 * aside.abs());
                    let tip = start + turn(a + aside * 2.5) * len;
                    let mid = start.lerp(tip, 0.45);
                    let color = gray(&mut r, 0.55 * shade, shade);
                    // Needles shade each other where they meet.
                    c.stroke(start, mid, 1.1, 1.1, color.map(|c| c * 0.35));
                    c.stroke(mid, tip, 1.1, 0.6, color);
                }
            }
        }
        Sprig::Broad | Sprig::Compound | Sprig::Bare => unreachable!(),
    }
    c.finish()
}

/// What sets one conifer apart from others of the same species.
struct Character {
    /// Share of the height below the crown.
    fork: f32,
    /// How far the outline strays from the profile.
    uneven: f32,
    phase: [f32; 3],
    /// Meters to the side for each meter up.
    lean: Vec2,
    /// Meters that the middle of the trunk stands out.
    bow: Vec2,
    /// Dead limbs below the crown, and brown needles in the shade.
    old: bool,
    /// The top loses boughs in dry years.
    thin: bool,
}

impl Character {
    fn new(s: Species, h: &Habit, shape: usize, r: &mut Rng) -> Self {
        let pine = s.sprig() == Sprig::Tuft;
        let old = shape == 1;
        let mut aside = |k: f32| Vec2::from_angle(r.range(0.0, TAU)) * k * r.range(0.5, 1.0);
        let lean = aside(if pine { 0.06 } else { 0.015 });
        let bow = aside(h.height * if pine { 0.02 } else { 0.006 });
        Self {
            fork: h.fork + if old { 0.12 } else { 0.0 },
            uneven: if pine { 0.3 } else { 0.26 } + [0.0, 0.08, 0.16][shape],
            phase: std::array::from_fn(|_| r.range(0.0, TAU)),
            lean,
            bow,
            old,
            thin: shape == 2,
        }
    }

    /// Where the crown bulges and where there are gaps, from -1 to 1, toward an
    /// angle at a share of the crown's height.
    fn lump(&self, a: f32, t: f32) -> f32 {
        let [p, q, w] = self.phase;
        ((a + p + 5.0 * t).sin() + (2.0 * a + q - 9.0 * t).sin() + (3.0 * a + w + 17.0 * t).sin())
            / 3.0
    }
}

/// Cards that make a conifer's crown: whorls of branches off one trunk.
fn conifer(
    s: Species,
    h: &Habit,
    shape: usize,
    r: &mut Rng,
    level: usize,
    day: u32,
    leaf: MaterialId,
) -> Builder {
    let mut b = Builder::new();
    let coarse = level > 0;
    // From afar, half of the boughs stand for all, but wider.
    let sparse = level > 1;
    let wider = if sparse { 1.5 } else { 1.0 };
    let height = h.height;
    let radius = height * h.spread;
    let bark = Surface::BarkPlates.into();
    let dead_wood = Skin::new(bark, h.bark[0]);
    // Needles hide most of each limb, or pines look brown from afar.
    let limb = Skin::new(bark, mix(h.bark[0], rgb(0x20241c), 0.9));
    let foliage = s.foliage(shape, day);
    let girth = height * h.girth;
    let sides = if coarse { 4 } else { 8 };
    // Crews saw off low boughs, and leave the others as they grew.
    let grown = s.habit();
    let raised = h.fork != grown.fork;
    let c = Character::new(s, &grown, shape, r);
    let trunk = |z: f32| (c.lean * z + c.bow * (PI * z / height).sin()).extend(z);
    let cuts: &[f32] = if coarse {
        &[0.0, 0.5, 0.99]
    } else {
        &[0.0, FLARE / height, 0.25, 0.5, 0.75, 0.99]
    };
    let path: Vec<Vec3> = cuts.iter().map(|t| trunk(t * height)).collect();
    let mut radii: Vec<f32> = cuts.iter().map(|t| girth * (1.0 - 0.95 * t)).collect();
    if !coarse {
        radii[0] *= 1.3;
    }
    // Old ponderosas are orange down to the foot.
    let tones = if c.old && s == Species::Ponderosa {
        [h.bark[1]; 2]
    } else {
        h.bark
    };
    let spruce = s.sprig() == Sprig::Spray;
    // Coarse boughs cast no shadows on the trunk.
    let tones = if coarse && spruce {
        tones.map(|c| mix(c, rgb(0x20241c), 0.5))
    } else {
        tones
    };
    stem(&mut b, bark, tones, girth, &path, &radii, sides);
    let (whorls, arms) = if spruce { (34, 7) } else { (18, 6) };
    let bottom = height * c.fork;
    let whorls = (whorls as f32 * (1.0 - c.fork) / (1.0 - grown.fork)).round() as usize;
    if !coarse && c.fork > 0.12 && !raised && h.open.is_none() {
        let r = &mut r.clone();
        let dead = if c.old { 12 } else { 6 };
        for k in 0..dead {
            let a = k as f32 * 2.4 + r.range(-0.5, 0.5);
            let root = trunk(bottom * r.range(0.35, 1.1));
            let len = height * h.spread * r.range(0.2, 0.7);
            let tip = root + Vec3::new(a.cos(), a.sin(), r.range(-0.3, 0.05)) * len;
            b.tube(dead_wood, root, tip, girth * 0.14, girth * 0.03, 3, false);
        }
    }
    let mut spin = 0.0f32;
    for w in 0..whorls {
        let t = (w as f32 + r.range(-0.2, 0.2)).max(0.0) / whorls as f32;
        let z = bottom + (height - bottom) * t;
        let reach = (h.profile)(t) * radius;
        let gap = (height - bottom) / whorls as f32;
        spin += 2.4;
        for k in 0..arms {
            // Coarse trees have the same boughs, made of fewer cards.
            let r = &mut Rng::new(r.bits());
            if sparse && (w + k) % 2 == 1 {
                continue;
            }
            let a = spin + (k as f32 + r.range(-0.3, 0.3)) / arms as f32 * TAU;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            // Long and short boughs leave a ragged edge.
            let short = if spruce { 0.62 } else { 0.45 };
            let lump = c.lump(a, t);
            let long = if spruce && r.chance(0.12) { 1.2 } else { 1.0 };
            let len = reach * r.range(short, 1.04) * long * (1.0 + c.uneven * lump) + 0.12;
            // Old pines lose branches here and there.
            if !spruce && t < 0.8 && r.chance(0.14) {
                continue;
            }
            // Sky shows between the limbs.
            let sky = t < 0.9 && lump < -0.95 + c.uneven;
            if sky || c.thin && t > 0.72 && r.chance(0.4) {
                continue;
            }
            let color = mix(foliage.colors[0], foliage.colors[1], r.unit());
            let color = if c.old {
                mix(color, rgb(0x6a5a44), 0.25 * (1.0 - t).powi(3))
            } else {
                color
            };
            // Coarse boughs cast no shadows on each other, so darken some.
            let color = if coarse {
                let most = if spruce { 0.45 } else { 0.3 };
                mix(color, rgb(0x181c16), r.range(0.05, most))
            } else {
                color
            };
            // Boughs leave the trunk at any height, or the crown stacks up in
            // plates.
            let root = trunk((z + r.range(-0.55, 0.55) * gap).min(height * 0.985));
            let tip = root + out * len + Vec3::Z * len * (h.rise + 0.45 * t * t);
            let hang = len * if spruce { 0.22 } else { 0.42 };
            // The lowest boughs left end at different heights.
            let low = (root.z.min(tip.z) - hang) / height - 0.025 * (1.0 + lump);
            let street = root.x + out.x * len + out.y.abs() * len * 0.42 > height * 0.05;
            if raised && low < h.fork || street && h.open.is_some_and(|up| low < up) {
                continue;
            }
            if spruce {
                let dir = (tip - root).normalize();
                let side = Vec3::Z.cross(out);
                let half = (len * wider * if coarse { 0.5 } else { 0.42 }).max(0.25);
                let tilts = [0.55f32, -0.55];
                let tilts = if coarse {
                    &tilts[k % 2..=k % 2]
                } else {
                    &tilts[..]
                };
                for tilt in tilts {
                    // Sprays face many ways, or the sunny half shines evenly.
                    let turned = side * r.range(-0.7, 0.7);
                    let n = (out * 0.65 + Vec3::Z * r.range(0.45, 0.95) + turned).normalize();
                    let across = (side * tilt.cos() + Vec3::Z * tilt.sin()) * half;
                    bough(&mut b, leaf, color, 0.5, [root, dir * len, across], n);
                }
            } else {
                if !coarse {
                    b.sky = 140;
                    b.tube(limb, root, tip, girth * 0.22, girth * 0.06, 3, false);
                }
                let dir = (tip - root).normalize();
                let side = Vec3::Z.cross(out);
                let size = len.max(height * 0.055);
                let start = root + dir * (len - size * 0.82);
                let (tilts, wide): (&[f32], f32) = if coarse {
                    (&[0.5, -0.6], 0.52 * wider)
                } else {
                    (&[0.1, 1.1, -0.9], 0.46)
                };
                for tilt in tilts {
                    let tilt = tilt + r.range(-0.25, 0.25);
                    let across = (side * tilt.cos() + Vec3::Z * tilt.sin()) * size * wide;
                    let n = (out * 0.7 + Vec3::Z * 0.6 + across.normalize() * 0.35).normalize();
                    bough(&mut b, leaf, color, 0.7, [start, dir * size, across], n);
                }
            }
        }
    }
    b
}

/// A stiff card which darkens to `inner` toward the trunk, where the crown
/// shades itself.
fn bough(b: &mut Builder, mat: MaterialId, c: Color, inner: f32, at: [Vec3; 3], n: Vec3) {
    let dark = c.map(|v| (v as f32 * inner) as u8);
    let sky = (140.0 * inner) as u8;
    shaded(b, mat, [(dark, sky), (c, 245)], at, WHOLE, n, true);
}

/// A card from `at[0]`, growing along `at[1]` and spanning `at[2]` to each
/// side.  Faces the side that `n` points to.
fn card(b: &mut Builder, mat: MaterialId, c: Color, at: [Vec3; 3], n: Vec3, stiff: bool) {
    let sky = b.sky;
    shaded(b, mat, [(c, sky); 2], at, WHOLE, n, stiff);
}

/// A card with a color and a share of the sky at the root, and at the tip.
fn shaded(
    b: &mut Builder,
    mat: MaterialId,
    ends: [(Color, u8); 2],
    at: [Vec3; 3],
    cell: Cell,
    n: Vec3,
    stiff: bool,
) {
    let [root, grow, across] = at;
    let mut across = across;
    if across.cross(grow).dot(n) < 0.0 {
        across = -across;
    }
    let t: Vec4 = across.normalize_or(Vec3::X).extend(1.0);
    let mut corner = |p: Vec3, u: f32, tip: bool| {
        let (c, sky) = ends[tip as usize];
        // Alpha is how much the leaves flutter.
        let flutter = match (stiff, tip) {
            (true, false) => 0,
            (true, true) => 90,
            (false, _) => 200,
        };
        b.sky = sky;
        let uv = cell[0] + (cell[1] - cell[0]) * Vec2::new(u, if tip { 0.0 } else { 1.0 });
        b.vertex(p, n, t, uv, [c[0], c[1], c[2], flutter])
    };
    let v = [
        corner(root - across, 0.0, false),
        corner(root + across, 1.0, false),
        corner(root + across + grow, 1.0, true),
        corner(root - across + grow, 0.0, true),
    ];
    b.indices(mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
}

/// A card centered on `p`, turned roughly toward `n`.
fn puff(b: &mut Builder, mat: MaterialId, c: Color, p: Vec3, n: Vec3, size: f32, r: &mut Rng) {
    let wild = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let face = (n + wild * 0.95).normalize_or(n);
    let (x, y) = face.any_orthonormal_pair();
    let (sin, cos) = r.range(0.0, TAU).sin_cos();
    let (x, y) = (x * cos + y * sin, y * cos - x * sin);
    let shading = (n + face * 0.12 + Vec3::Z * 0.25).normalize_or(Vec3::Z);
    let half = size / 2.0;
    card(
        b,
        mat,
        c,
        [p - y * half, y * size, x * half],
        shading,
        false,
    );
}

struct Skins {
    leaf: MaterialId,
    twig: MaterialId,
}

/// Trunk or branch in one piece, whose bark is old where the wood is `girth`
/// thick.
fn stem(
    b: &mut Builder,
    mat: MaterialId,
    bark: [Color; 2],
    girth: f32,
    path: &[Vec3],
    radii: &[f32],
    sides: u32,
) {
    let base = b.vertex_count() as u32;
    let sky = b.sky;
    // Thick trunks have coarse bark.
    let mut fine = (0.2 / girth).sqrt().clamp(0.6, 1.2);
    let around = TAU * radii[1];
    // Half of the furrowed texture repeats, and whole repeats leave no seam.
    // Between plates, a seam looks like a furrow.
    if mat == Surface::Bark.into() && around * fine > 0.4 {
        fine = (around * fine * 2.0).round() / 2.0 / around;
    }
    let mut x = Vec3::X;
    let mut run = 0.0;
    for i in 0..path.len() {
        let ahead = path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)];
        let axis = ahead.normalize_or(Vec3::Z);
        // Carry the ring along the bend without a twist.
        x = (x - axis * x.dot(axis)).normalize_or(axis.any_orthonormal_vector());
        let y = axis.cross(x);
        if i > 0 {
            run += path[i].distance(path[i - 1]);
        }
        let slope = (radii[i.saturating_sub(1)] - radii[(i + 1).min(path.len() - 1)])
            / ahead.length().max(1e-4);
        let mut color = mix(bark[0], bark[1], (1.0 - radii[i] / girth).clamp(0.0, 1.0));
        b.sky = sky;
        if path[i].z < 0.05 {
            // Soil splashes up, and the ground hides half of the sky.
            color = mix(color, rgb(0x6e6050), 0.25);
            b.sky = (sky as f32 * 0.65) as u8;
        }
        for k in 0..=sides {
            let t = k as f32 / sides as f32;
            let (sin, cos) = (t * TAU).sin_cos();
            let out = x * cos + y * sin;
            let n = (out + axis * slope).normalize();
            let tangent = (y * cos - x * sin).extend(1.0);
            let uv = Vec2::new(t * around, run) * fine;
            b.vertex(path[i] + out * radii[i], n, tangent, uv, color);
        }
    }
    b.sky = sky;
    let ring = sides + 1;
    let mut idx = Vec::with_capacity((path.len() - 1) * sides as usize * 6);
    for i in 0..path.len() as u32 - 1 {
        for k in 0..sides {
            let q = base + i * ring + k;
            idx.extend([q, q + 1, q + ring + 1, q, q + ring + 1, q + ring]);
        }
    }
    b.indices(mat, &idx);
}

fn deciduous(
    h: &Habit,
    k: &Skeleton,
    r: &mut Rng,
    level: usize,
    foliage: &Foliage,
    skins: &Skins,
) -> Builder {
    /// Shares of the trunk's thickness.  Thinner than this, twigs stand for the
    /// branch.
    const THIN: [f32; 3] = [0.065, 0.15, 0.24];
    /// One twig stands for this many, at this size.
    const TWIGS: [usize; 3] = [1, 2, 4];
    const SIZE: [f32; 3] = [1.0, 1.4, 1.9];
    let mut b = Builder::new();
    let coarse = level > 0;
    let bark = Surface::Bark.into();
    let girth = h.height * h.girth;
    let bare = foliage.share < 0.35;
    let thin = girth * THIN[level];
    for l in &k.limbs {
        if l.radii[0] < thin {
            continue;
        }
        let sides = match l.radii[0] {
            w if w > 0.11 => 8,
            w if w > 0.05 => 5,
            _ => 3,
        };
        // Inside a leafy crown is shade.
        let depth = ((l.path[0] - k.crown.0) / k.crown.1).length().min(1.0);
        b.sky = if bare {
            255
        } else {
            (120.0 + 110.0 * depth) as u8
        };
        let step = match l.radii[0] {
            _ if coarse => 3 * level,
            // Bends of thin branches hardly show.
            w if w < 0.03 => 2,
            _ => 1,
        };
        if step > 1 {
            // Without the ring above the flare, the shadow would be wider than the
            // trunk.
            let foot = (l.path[0].z < 0.05) as usize;
            let kept: Vec<usize> = (0..foot)
                .chain((foot..l.path.len() - 1).step_by(step))
                .chain([l.path.len() - 1])
                .collect();
            let path: Vec<Vec3> = kept.iter().map(|&i| l.path[i]).collect();
            let radii: Vec<f32> = kept.iter().map(|&i| l.radii[i]).collect();
            let sides = if coarse { (sides / 2).max(3) } else { sides };
            stem(&mut b, bark, h.bark, girth, &path, &radii, sides);
        } else {
            stem(&mut b, bark, h.bark, girth, &l.path, &l.radii, sides);
        }
    }
    let tint = mix(h.bark[0], rgb(0x54483e), 0.6);
    for (i, a) in k.anchors.iter().enumerate() {
        if !i.is_multiple_of(TWIGS[level]) {
            continue;
        }
        let rel = (a.at - k.crown.0) / k.crown.1;
        let n = (rel * Vec3::new(1.0, 1.0, 0.8)).normalize_or(Vec3::Z);
        let depth = rel.length().min(1.0);
        let grow = h.card * a.size * SIZE[level];
        let leafy = !bare && r.chance(foliage.share.max(0.5));
        let (mat, color, turns) = if leafy {
            let inside = 95.0 + 70.0 * (1.0 - foliage.share);
            let lit = depth * (0.72 + 0.28 * rel.z.clamp(-1.0, 1.0));
            b.sky = (inside + (245.0 - inside) * lit) as u8;
            let [a, b] = [foliage.colors, foliage.fall].map(|[a, b]| mix(a, b, r.unit()));
            // The outer leaves turn first.
            let late = 0.65 * r.unit() + 0.35 * (1.0 - depth);
            let turned = (foliage.turned * 2.2 - late * 1.2).clamp(0.0, 1.0);
            let color = mix(a, b, turned);
            (skins.leaf, color, if coarse { 1 } else { 2 })
        } else {
            b.sky = (150.0 + 90.0 * depth) as u8;
            (skins.twig, tint, 1)
        };
        let side = a.dir.any_orthonormal_vector();
        let start = r.range(0.0, PI);
        for turn in 0..turns {
            let (sin, cos) = (start + turn as f32 * PI / 2.0).sin_cos();
            let across = (side * cos + a.dir.cross(side) * sin) * grow * 0.5;
            let color = [(color, b.sky); 2];
            let at = [a.at - a.dir * grow * 0.06, a.dir * grow, across];
            shaded(&mut b, mat, color, at, quarter(r.below(4)), n, !leafy);
        }
    }
    b
}

/// Shares of the height below the crowns which crews raised over a street.
const RAISED: [f32; 3] = [0.35, 0.42, 0.5];
/// For crowns cut on the side of the street alone: how many shapes, and the
/// shares of the height below the crown and below the end of the cut.
const CUT: (usize, [f32; 2]) = (2, [0.3, 0.7]);
/// Conifers get one shape without boughs below this share of the height, and
/// one without boughs toward the street up to the second share.
const LIMBED: [f32; 2] = [0.25, 0.5];

struct Model {
    mesh: MeshHandle,
    /// Whether the crown is cut on the side of +x.
    open: bool,
    /// Greatest radius, and greatest x, below each multiple of `Model::STEP`.
    widths: Vec<[f32; 2]>,
}

impl Model {
    /// Meters, before each tree is scaled.
    const STEP: f32 = 0.25;

    fn new(mesh: MeshHandle, finest: &MeshData, height: f32, open: bool) -> Self {
        let mut widths = vec![[0.0f32; 2]; (height * 1.2 / Self::STEP) as usize];
        for t in finest.indices.as_chunks::<3>().0 {
            let t = t.map(|i| finest.positions[i as usize]);
            let low = t.iter().fold(f32::MAX, |l, p| l.min(p.z));
            let i = ((low / Self::STEP).max(0.0) as usize).min(widths.len() - 1);
            for p in t {
                widths[i] = wider(widths[i], [p.truncate().length(), p.x]);
            }
        }
        for i in 1..widths.len() {
            widths[i] = wider(widths[i], widths[i - 1]);
        }
        Self { mesh, open, widths }
    }

    /// Radius and x which all parts below `height` keep to.
    fn width(&self, height: f32) -> [f32; 2] {
        let i = (height / Self::STEP).max(0.0) as usize;
        self.widths[i.min(self.widths.len() - 1)]
    }
}

fn wider([a, b]: [f32; 2], [c, d]: [f32; 2]) -> [f32; 2] {
    [a.max(c), b.max(d)]
}

/// A tree which keeps out of the way of buses.
pub(crate) struct Trimmed {
    pub mesh: MeshHandle,
    /// Factor for the width.
    pub fit: f32,
    /// Whether +x must face the buses.
    pub open: bool,
}

/// Tree meshes for one day of the year.
pub struct Trees {
    /// `SHAPES` of each species, those with raised crowns, and those with cut
    /// ones.
    models: HashMap<Species, Vec<Model>>,
    images: Vec<TextureId>,
    /// Pictures of single conifers and groups, for far forests.
    stand: MaterialId,
    /// Width of such a conifer over the height.
    aspects: HashMap<Species, f32>,
    /// Shades the ground below a tree whose leaves cast no shadows.
    core: MaterialId,
}

pub const SHAPES: usize = 3;

impl Trees {
    /// `day` of the year, 1 to 366.  Takes a while: build once per session.
    pub fn new(up: &Uploader, day: u32) -> Self {
        let kinds = [
            Sprig::Broad,
            Sprig::Compound,
            Sprig::Bare,
            Sprig::Spray,
            Sprig::Tuft,
        ];
        let mut images = Vec::new();
        let sprigs: HashMap<Sprig, (Image, MaterialId)> = kinds
            .into_iter()
            .map(|k| {
                let image = sprig(k);
                images.push(up.create_image(image.clone()));
                let bare = k == Sprig::Bare;
                let material = up.add_material(&Material {
                    shading: Shading::Foliage {
                        translucency: match k {
                            Sprig::Bare => 0.0,
                            Sprig::Spray | Sprig::Tuft => 0.15,
                            _ => 0.55,
                        },
                        wind: if bare { 0.05 } else { 0.12 },
                    },
                    color_map: images.last().copied(),
                    double_sided: true,
                    alpha_test: true,
                    roughness: 0.9,
                    ..Material::default()
                });
                (k, (image, material))
            })
            .collect();
        let twig = sprigs[&Sprig::Bare].1;
        let work: Vec<(Species, u64)> = Species::ALL
            .into_iter()
            .flat_map(|s| {
                let more = if s.evergreen() {
                    LIMBED.len()
                } else if s.raises() {
                    RAISED.len() + CUT.0
                } else {
                    0
                };
                (0..(SHAPES + more) as u64).map(move |i| (s, i))
            })
            .collect();
        let build = |&(s, i): &(Species, u64)| {
            let skins = Skins {
                leaf: sprigs[&s.sprig()].1,
                twig,
            };
            let mut h = s.habit();
            let trimmed = (i as usize).checked_sub(SHAPES);
            if s.evergreen() {
                match trimmed {
                    Some(0) => h.fork = LIMBED[0],
                    Some(_) => h.open = Some(LIMBED[1]),
                    None => {}
                }
            } else if let Some(trimmed) = trimmed {
                h.fork = RAISED.get(trimmed).copied().unwrap_or(CUT.1[0]);
                h.droop = 1.0;
                h.open = (trimmed >= RAISED.len()).then_some(CUT.1[1]);
            }
            let seed = s as u64 * 101 + i * 7 + 3;
            let r = &mut Rng::new(seed);
            // From the finest, with the smallest size for each.
            let crowns: Vec<(Builder, f32)> = if s.evergreen() {
                let shape = if trimmed.is_some() { 0 } else { i as usize };
                let level = |(level, size)| {
                    let r = &mut Rng::new(seed);
                    let b = conifer(s, &h, shape, r, level, day, skins.leaf);
                    (b, size)
                };
                [(0, 0.3), (1, 0.075), (2, 0.03)].map(level).into()
            } else {
                let k = limbs::skeleton(&h, r);
                let foliage = s.foliage(i as usize, day);
                let sizes = [0.3, 0.15, 0.075].into_iter().enumerate();
                let level = |(level, size)| (deciduous(&h, &k, r, level, &foliage, &skins), size);
                sizes.map(level).collect()
            };
            let mut lods: Vec<Lod> = crowns
                .into_iter()
                .map(|(b, size)| lod(b.finish(), size))
                .collect();
            let bare = !s.evergreen() && s.foliage(i as usize, day).share < 0.35;
            let (picture, above, span) = impostor(&lods[0].mesh, &sprigs, bare, s.evergreen());
            let id = up.create_compressed_image(stack(&picture, &above), false);
            let skin = up.add_material(&Material {
                overhead: true,
                ..whole(id, bare, s.evergreen())
            });
            // The widest part of the crown, and the top.
            let roof = if s.evergreen() {
                [h.fork + 0.06, 1.0]
            } else {
                [h.fork + 0.35 * (1.0 - h.fork), 0.95]
            };
            lods.push(lod(cards(skin, span, bare, roof), 0.006));
            // Shadows and mirrors are too coarse for the finest level.
            let baked = Baked {
                image: picture,
                aspect: span.x / span.y,
            };
            let mesh = up.upload_close_lods(&lods, 1);
            (
                Model::new(mesh, &lods[0].mesh, h.height, h.open.is_some()),
                id,
                baked,
            )
        };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
        let mut models: HashMap<Species, Vec<Model>> = HashMap::new();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::thread::scope(|scope| {
            let run = || {
                let mut out = Vec::new();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(w) = work.get(i) else { break };
                    out.push((i, build(w)));
                }
                out
            };
            let hands: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
            let mut all: Vec<_> = hands.into_iter().flat_map(|h| h.join().unwrap()).collect();
            all.sort_by_key(|d| d.0);
            all
        });
        let mut pictures = Pictures::new();
        for (i, (model, id, baked)) in done {
            models.entry(work[i].0).or_default().push(model);
            images.push(id);
            pictures.entry(work[i].0).or_default().push(baked);
        }
        let mean =
            |b: &Vec<Baked>| b[..SHAPES].iter().map(|b| b.aspect).sum::<f32>() / SHAPES as f32;
        let aspects = pictures.iter().map(|(&s, b)| (s, mean(b))).collect();
        let [picture, lean] = mass::paint(&pictures);
        let picture = up.create_image(picture);
        let lean = up.create_compressed_image(lean, true);
        images.extend([picture, lean]);
        let stand = up.add_material(&Material {
            normal_map: Some(lean),
            ..whole(picture, false, true)
        });
        let core = up.add_material(&Material {
            shadow_only: true,
            ..Material::plain([1.0; 3], 0.95)
        });
        Self {
            models,
            images,
            stand,
            aspects,
            core,
        }
    }

    /// Remove instances of the meshes first.
    pub fn free(&self, up: &Uploader) {
        self.models
            .values()
            .flatten()
            .for_each(|m| up.free_mesh(m.mesh));
        self.images.iter().for_each(|&i| up.free_image(i));
    }

    /// Mesh of a species, and the height that the mesh has.
    pub fn mesh(&self, s: Species, shape: usize) -> (MeshHandle, f32) {
        (self.models[&s][shape % SHAPES].mesh, s.habit().height)
    }

    /// Radius and greatest x of a tree below `height`, all before the tree is
    /// scaled.
    pub fn width(&self, mesh: MeshHandle, height: f32) -> Option<[f32; 2]> {
        let m = self.models.values().flatten().find(|m| m.mesh == mesh)?;
        Some(m.width(height))
    }

    /// Tree which keeps within `room` of the trunk below `height`, both before
    /// the tree is scaled.  `aside` tells that buses pass on one side only.
    pub(crate) fn beside(
        &self,
        s: Species,
        shape: usize,
        room: f32,
        height: f32,
        aside: bool,
    ) -> Trimmed {
        /// Trees get no thinner than this.
        const THIN: f32 = 0.45;
        /// What a trimmed crown must gain to replace the natural one.
        const GAIN: f32 = 0.1;
        let (natural, trimmed) = self.models[&s].split_at(SHAPES);
        let fit = |m: &Model| {
            let [radius, x] = m.width(height);
            (room / if m.open { x } else { radius }).clamp(THIN, 1.0)
        };
        let keep = |m: &Model| Trimmed {
            mesh: m.mesh,
            fit: fit(m),
            open: m.open,
        };
        let natural = keep(&natural[shape % SHAPES]);
        if natural.fit == 1.0 {
            return natural;
        }
        // Crews cut no more than they must.
        let pick = |open: bool| {
            let mut fits = trimmed.iter().filter(|m| m.open == open && fit(m) == 1.0);
            let first = fits.next();
            fits.next().filter(|_| shape % 2 == 1).or(first)
        };
        let best = || {
            let all = trimmed.iter().filter(|m| aside || !m.open);
            all.max_by(|a, b| fit(a).total_cmp(&fit(b)))
        };
        pick(false)
            .or_else(|| pick(true).filter(|_| aside))
            .or_else(best)
            .map(keep)
            .filter(|m| m.fit > natural.fit + GAIN)
            .unwrap_or(natural)
    }
}

fn lod(mesh: MeshData, screen_size: f32) -> Lod {
    Lod { mesh, screen_size }
}

/// A picture of a whole tree.
fn whole(picture: TextureId, bare: bool, evergreen: bool) -> Material {
    Material {
        shading: Shading::Foliage {
            translucency: match (bare, evergreen) {
                (true, _) => 0.0,
                (_, true) => 0.25,
                _ => 0.4,
            },
            wind: 0.03,
        },
        color_map: Some(picture),
        double_sided: true,
        alpha_test: true,
        roughness: 0.8,
        ..Material::default()
    }
}

/// Width of the view from above over that of the views from the sides.
const ABOVE: f32 = 1.1;

/// Two views of a tree, side by side, one from above, and the width and height
/// of the first two in meters.
fn impostor(
    mesh: &MeshData,
    sprigs: &HashMap<Sprig, (Image, MaterialId)>,
    bare: bool,
    evergreen: bool,
) -> (Image, Image, Vec2) {
    const SIZE: [usize; 2] = [256, 256];
    let bounds = mesh
        .positions
        .iter()
        .fold(Vec3::ZERO, |m, p| m.max(p.abs()));
    let span = Vec2::new(bounds.x.max(bounds.y) * 2.04, bounds.z * 1.01);
    let mut canvas = Canvas::new(SIZE[0] * 2, SIZE[1]);
    // Paint the shade of the crown into the picture: dark by the trunk, under
    // the boughs, and in the gaps between clumps.
    let clump = 9.0 / span.y;
    let gap = |p: Vec3| {
        let q = p * clump;
        (q.x * 1.9 + q.z).sin() + (q.y * 2.1 - q.z * 1.3).sin() + (q.z * 2.6 + q.x).sin()
    };
    // Turned toward the eye, the crown is dark low down instead.
    let mut above = mesh.clone();
    let half = span.x * 0.5 * ABOVE;
    for (o, p) in above.occlusion.iter_mut().zip(&mut above.positions) {
        let shade = (0.4 + 0.6 * p.z / span.y) * (0.78 + 0.16 * gap(*p));
        *o = (*o as f32 * shade.clamp(0.0, 1.0)) as u8;
        *p = Vec3::new(p.z, p.x, p.y + half);
    }
    let mut mesh = mesh.clone();
    for (o, p) in mesh.occlusion.iter_mut().zip(&mesh.positions) {
        let edge = p.truncate().length() / (span.x * 0.5) + 0.35 * p.z / span.y;
        // Boughs of conifers are dark at the root already.
        let base = if evergreen { 0.7 } else { 0.35 };
        let shade = (base + 0.75 * edge).min(1.0) * (0.78 + 0.16 * gap(*p));
        *o = (*o as f32 * shade.clamp(0.0, 1.0)) as u8;
    }
    let mesh = &mesh;
    let mut bark = rtd_render::srgb(Surface::Bark.average());
    if evergreen {
        // Boughs in front shade the trunk.
        bark = bark.map(|v| v * 0.3);
    }
    let paint = |m: MaterialId| {
        sprigs
            .values()
            .find(|s| s.1 == m)
            .map_or(Paint::Flat(bark), |s| Paint::Image(&s.0))
    };
    for view in 0..2 {
        let turn = view as f32 * PI / 2.0;
        picture(&mut canvas, view * SIZE[0], SIZE, span, turn, mesh, paint);
    }
    let mut top = Canvas::new(SIZE[0], SIZE[1]);
    let square = Vec2::splat(half * 2.0);
    picture(&mut top, 0, SIZE, square, 0.0, &above, paint);
    // Thin crowns keep their density at the alpha test, but two crossed pictures
    // of needles would hide all of the sky.
    const DENSE: f32 = 1.4;
    const TWIGS: f32 = 0.65;
    let crown = if evergreen { 0.65 } else { DENSE };
    let leaves = |m: MaterialId| sprigs.iter().any(|(k, s)| *k != Sprig::Bare && s.1 == m);
    let mut heights: Vec<f32> = mesh
        .sections
        .iter()
        .filter(|s| leaves(s.material))
        .flat_map(|s| &mesh.indices[s.indices.start as usize..s.indices.end as usize])
        .map(|&i| mesh.positions[i as usize].z)
        .collect();
    heights.sort_by(f32::total_cmp);
    // The trunk stays whole below the leaves, and between the few lowest boughs.
    let lowest = heights.get(heights.len() / 6).copied().unwrap_or(span.y);
    let trunk = ((1.0 - lowest / span.y) * SIZE[1] as f32) as usize;
    let mut picture = canvas.finish();
    for (i, p) in picture.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let dense = if i / (SIZE[0] * 2) < trunk {
            crown
        } else {
            DENSE
        };
        p[3] = if bare {
            // Two crossed pictures hide more than one, except where a limb hides
            // all in both.
            let gap = 1.0 - p[3] as f32 / 255.0;
            (255.0 * (1.0 - gap.powf(TWIGS))) as u8
        } else {
            (p[3] as f32 * dense).min(255.0) as u8
        };
    }
    (picture, top.finish(), span)
}

/// `below` under the left half of `image`, which is twice as wide.
fn stack(image: &Image, below: &Image) -> Image {
    let row = below.width as usize * 4;
    let mut rgba = image.rgba.clone();
    for line in below.rgba.chunks_exact(row) {
        rgba.extend_from_slice(line);
        // The corner holds the mean color, without coverage.
        rgba.extend(below.rgba[..4].repeat(row / 4));
    }
    Image {
        width: image.width,
        height: image.height + below.height,
        rgba,
    }
}

/// Two crossed cards for a picture, and a low pyramid for the view from above.
/// `roof` holds the shares of the height at the edge and at the tip.
fn cards(mat: MaterialId, span: Vec2, bare: bool, roof: [f32; 2]) -> MeshData {
    let mut b = Builder::new();
    // Twigs shade each other, which a flat picture cannot.
    let shade = rgb(if bare { 0x9a9a9a } else { 0xf4f4f4 });
    for view in 0..2 {
        let (sin, cos) = (view as f32 * PI / 2.0).sin_cos();
        let right = Vec3::new(-sin, cos, 0.0) * span.x / 2.0;
        let u = view as f32 * 0.5;
        let up = Vec3::Z * span.y;
        let mut vertex = |p: Vec3, uv: Vec2| {
            let n = (p.with_z(p.z * 0.4) / span.x + Vec3::Z * 0.6).normalize();
            b.vertex(p, n, right.normalize().extend(1.0), uv, shade)
        };
        let v = [
            vertex(-right, Vec2::new(u, 0.5)),
            vertex(right, Vec2::new(u + 0.5, 0.5)),
            vertex(right + up, Vec2::new(u + 0.5, 0.0)),
            vertex(up - right, Vec2::new(u, 0.0)),
        ];
        b.indices(mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
    }
    let mut vertex = |x: f32, y: f32, up: f32| {
        let out = Vec3::new(x, y, 0.0);
        let p = out * span.x * 0.5 * ABOVE + Vec3::Z * span.y * up;
        // Inside the edge of the picture, or the one above would show there.
        let uv = Vec2::new(0.25 + 0.245 * x, 0.75 - 0.245 * y);
        b.vertex(
            p,
            (out + Vec3::Z).normalize(),
            Vec4::X.with_w(1.0),
            uv,
            shade,
        )
    };
    let tip = vertex(0.0, 0.0, roof[1]);
    let edge =
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| vertex(x, y, roof[0]));
    for i in 0..4 {
        b.indices(mat, &[edge[i], edge[(i + 1) % 4], tip]);
    }
    b.finish()
}
