//! Turns age, build, and a face seed into MakeHuman target weights.

use glam::Vec3;
use rand::{RngExt, SeedableRng};
use rand_distr::StandardNormal;
use rand_pcg::Pcg32;
use rtd_passengers::Gender;

use crate::appearance::Appearance;
use crate::bones::{BONES, Bone, Side};
use crate::cage::along;
use crate::data::Data;

/// Pairs of opposite face targets, with the usual spread of each.
const FEATURES: &[(&str, &str, f32)] = &[
    ("nose-scale-horiz-decr", "nose-scale-horiz-incr", 0.32),
    ("nose-scale-vert-decr", "nose-scale-vert-incr", 0.3),
    ("nose-scale-depth-decr", "nose-scale-depth-incr", 0.32),
    ("nose-hump-decr", "nose-hump-incr", 0.4),
    ("nose-point-down", "nose-point-up", 0.35),
    ("nose-width1-decr", "nose-width1-incr", 0.35),
    ("nose-width3-decr", "nose-width3-incr", 0.4),
    ("nose-volume-decr", "nose-volume-incr", 0.35),
    ("nose-curve-concave", "nose-curve-convex", 0.3),
    ("mouth-scale-horiz-decr", "mouth-scale-horiz-incr", 0.32),
    ("mouth-scale-vert-decr", "mouth-scale-vert-incr", 0.28),
    ("mouth-trans-down", "mouth-trans-up", 0.25),
    (
        "mouth-lowerlip-volume-decr",
        "mouth-lowerlip-volume-incr",
        0.4,
    ),
    (
        "mouth-upperlip-volume-decr",
        "mouth-upperlip-volume-incr",
        0.4,
    ),
    ("mouth-cupidsbow-decr", "mouth-cupidsbow-incr", 0.4),
    ("eye-scale-decr", "eye-scale-incr", 0.22),
    ("eye-height2-decr", "eye-height2-incr", 0.28),
    ("eye-corner1-down", "eye-corner1-up", 0.3),
    ("eye-corner2-down", "eye-corner2-up", 0.35),
    ("eye-trans-in", "eye-trans-out", 0.2),
    ("eye-trans-down", "eye-trans-up", 0.18),
    ("eye-eyefold-down", "eye-eyefold-up", 0.4),
    ("chin-height-decr", "chin-height-incr", 0.35),
    ("chin-width-decr", "chin-width-incr", 0.4),
    ("chin-prominent-decr", "chin-prominent-incr", 0.35),
    ("chin-bones-decr", "chin-bones-incr", 0.4),
    ("chin-jaw-drop-decr", "chin-jaw-drop-incr", 0.3),
    ("cheek-bones-decr", "cheek-bones-incr", 0.4),
    ("cheek-volume-decr", "cheek-volume-incr", 0.4),
    ("cheek-trans-down", "cheek-trans-up", 0.3),
    ("ear-scale-decr", "ear-scale-incr", 0.3),
    ("ear-wing-decr", "ear-wing-incr", 0.35),
    ("ear-lobe-decr", "ear-lobe-incr", 0.4),
    ("forehead-scale-vert-decr", "forehead-scale-vert-incr", 0.3),
    ("forehead-temple-decr", "forehead-temple-incr", 0.35),
    ("forehead-trans-backward", "forehead-trans-forward", 0.3),
    ("forehead-nubian-decr", "forehead-nubian-incr", 0.2),
    ("eyebrows-angle-down", "eyebrows-angle-up", 0.15),
    ("eyebrows-trans-down", "eyebrows-trans-up", 0.35),
    ("eyebrows-trans-backward", "eyebrows-trans-forward", 0.3),
    ("head-scale-depth-decr", "head-scale-depth-incr", 0.2),
    ("head-scale-horiz-decr", "head-scale-horiz-incr", 0.2),
    (
        "head-back-scale-depth-decr",
        "head-back-scale-depth-incr",
        0.2,
    ),
    ("measure-neck-circ-decr", "measure-neck-circ-incr", 0.2),
    ("torso-vshape-decr", "torso-vshape-incr", 0.25),
    ("measure-hips-circ-decr", "measure-hips-circ-incr", 0.25),
    (
        "measure-shoulder-dist-decr",
        "measure-shoulder-dist-incr",
        0.25,
    ),
];

const HEADS: &[&str] = &[
    "head-oval",
    "head-round",
    "head-square",
    "head-rectangular",
    "head-triangular",
    "head-invertedtriangular",
    "head-diamond",
];

/// Splits `x` in 0..=1 between neighbors of evenly spaced stops.
fn between<const N: usize>(x: f32, stops: [f32; N]) -> [f32; N] {
    let mut w = [0.0; N];
    if x <= stops[0] {
        w[0] = 1.0;
        return w;
    }
    for i in 1..N {
        if x <= stops[i] {
            let t = (x - stops[i - 1]) / (stops[i] - stops[i - 1]);
            w[i - 1] = 1.0 - t;
            w[i] = t;
            return w;
        }
    }
    w[N - 1] = 1.0;
    w
}

/// The body's points for `a`, standing on z = 0, at the right height.
pub(crate) fn shape(data: &Data, a: &Appearance) -> Vec<Vec3> {
    let mut p = data.points.clone();
    let mut apply = |name: &str, w: f32| {
        if w.abs() > 1e-3 {
            data.target(name).each(|i, d| p[i] += d * w);
        }
    };
    let mut rng = Pcg32::seed_from_u64(a.look.seed ^ 0xface);
    let mut normal = |sd: f32| (rng.sample::<f32, _>(StandardNormal)).clamp(-2.2, 2.2) * sd;

    let age = a.age as f32;
    let ages = between(age, [1.0, 11.0, 24.0, 88.0]);
    // Faces age slowly at first.
    let ages = if age > 24.0 {
        let t = ((age - 24.0) / 64.0).clamp(0.0, 1.0).powf(1.25);
        [0.0, 0.0, 1.0 - t, t]
    } else {
        ages
    };
    let male = match a.gender {
        Gender::Woman => 0.04 + normal(0.05).abs(),
        Gender::Man => 0.96 - normal(0.05).abs(),
        Gender::Nonbinary => 0.5 + normal(0.18),
    }
    .clamp(0.0, 1.0);
    let bmi = a.body.mass / (a.body.height * a.body.height);
    let typical = 16.0 + 7.0 * ((age - 8.0) / 14.0).clamp(0.0, 1.0);
    let weight = if bmi < typical {
        0.5 + (bmi - typical) / 13.0
    } else {
        0.5 + (bmi - typical) / 26.0
    };
    let weight = between(weight.clamp(0.0, 1.0), [0.0, 0.5, 1.0]);
    let fitness =
        (0.45 + a.fitness * 0.35 + normal(0.08) - (age - 60.0).max(0.0) * 0.008).clamp(0.05, 0.95);
    let muscle = between(fitness, [0.0, 0.5, 1.0]);

    for (g, gw) in [("female", 1.0 - male), ("male", male)] {
        for (stage, sw) in ["baby", "child", "young", "old"].into_iter().zip(ages) {
            for (r, rw) in ["african", "asian", "caucasian"]
                .into_iter()
                .zip(a.features)
            {
                apply(&format!("{r}-{g}-{stage}"), gw * sw * rw);
            }
            for (m, mw) in ["min", "average", "max"].into_iter().zip(muscle) {
                let (m, mw) = match stage {
                    "baby" if m != "average" => continue,
                    "baby" => (m, 1.0),
                    _ => (m, mw),
                };
                for (w, ww) in ["min", "average", "max"].into_iter().zip(weight) {
                    apply(
                        &format!("{g}-{stage}-{m}muscle-{w}weight"),
                        gw * sw * mw * ww,
                    );
                }
            }
        }
    }

    // Children's faces differ less.
    let vary = 0.55 + 0.45 * ((age - 6.0) / 14.0).clamp(0.0, 1.0);
    for &(less, more, sd) in FEATURES {
        let w = normal(sd * vary * 1.15);
        apply(if w < 0.0 { less } else { more }, w.abs());
    }
    let head = normal(1.0);
    let which = ((head.abs() * 1000.0) as usize) % HEADS.len();
    apply(HEADS[which], (0.25 + 0.2 * head.abs().fract()) * vary);
    if a.features[1] > 0.4 {
        apply("eye-epicanthus-in", (a.features[1] - 0.3) * 0.7);
    }
    let old = ((age - 45.0) / 40.0).clamp(0.0, 1.0);
    apply("head-age-incr", old * 0.35);
    apply("eye-bag-incr", old * 0.4 + normal(0.12).abs());
    apply("neck-double-incr", (weight[2] * 0.8 + old * 0.15).min(0.8));
    if a.pregnant {
        apply("stomach-pregnant-incr", 0.75);
    }

    // Tall people are long in the leg, so stretch less evenly at first.
    let tall = |p: &[Vec3]| p[data.vertices + crate::bones::BONES].z - floor(data, p);
    let ratio = a.body.height / tall(&p);
    let stretch = ((ratio - 1.0) / 0.13).clamp(-0.9, 0.9);
    let which = if stretch < 0.0 { "min" } else { "max" };
    for (g, gw) in [("female", 1.0 - male), ("male", male)] {
        for (stage, sw) in ["child", "young", "old"].into_iter().zip(&ages[1..]) {
            let w = gw * sw * stretch.abs() * 0.7;
            if w > 1e-3 {
                data.target(&format!("{g}-{stage}-{which}height"))
                    .each(|i, d| p[i] += d * w);
            }
        }
    }
    let scale = a.body.height / tall(&p);
    let low = floor(data, &p);
    for v in &mut p {
        *v = (*v - Vec3::Z * low) * scale;
    }
    let children = ((age - 4.0) / 12.0).clamp(0.0, 1.0);
    lengthen_arms(data, &mut p, a.body.height * (0.295 + 0.025 * children));
    p
}

/// Makes the shoulder and the wrist `length` apart along the arm.  The
/// arms of MakeHuman's bodies are short: 0.28 of the height, where surveys
/// of people find about 0.32.
fn lengthen_arms(data: &Data, p: &mut [Vec3], length: f32) {
    for (k, side) in Side::BOTH.into_iter().enumerate() {
        let joint = |b: Bone| p[data.vertices + side.of(b) as usize];
        let [a, b, c] = [Bone::UpperArmL, Bone::ForearmL, Bone::HandL].map(joint);
        let more = length / (a.distance(b) + b.distance(c)) - 1.0;
        let range = side.of(Bone::UpperArmTwistL) as usize..=side.of(Bone::Pinky3L) as usize;
        let tips = BONES + 3 + k * 5;
        for (i, q) in p.iter_mut().enumerate() {
            let share = match i.checked_sub(data.vertices) {
                Some(j) => f32::from(u8::from(
                    range.contains(&j) || (tips..tips + 5).contains(&j),
                )),
                None => data.joints[i]
                    .iter()
                    .zip(data.weights[i])
                    .filter(|(j, _)| range.contains(&usize::from(**j)))
                    .map(|(_, w)| f32::from(w) / 255.0)
                    .sum(),
            };
            if share > 0.0 {
                let t = along(*q, a, b, c).0;
                let out = (b - a) * t.clamp(0.0, 1.0) + (c - b) * (t - 1.0).clamp(0.0, 1.0);
                *q += out * more * share;
            }
        }
    }
}

/// The lowest point of the clothing cage, which wraps the feet.
fn floor(data: &Data, p: &[Vec3]) -> f32 {
    let cage = &data.part("cage").vertex;
    cage.iter()
        .map(|&v| p[v as usize].z)
        .fold(f32::INFINITY, f32::min)
}
