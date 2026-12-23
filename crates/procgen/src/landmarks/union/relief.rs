//! Carving as height fields: how far the stone stands out at each point.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::kit::{Builder, Frame, Skin, shade};

/// Carves `height` over `[u0, u1, v0, v1]`, `d` meters out.  Cells where the
/// height is 0 or less stay open.
pub fn carve(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u0, u1, v0, v1]: [f32; 4],
    cell: f32,
    d: f32,
    height: impl Fn(Vec2) -> f32,
) {
    let n = ((u1 - u0) / cell).ceil().max(2.0) as usize;
    let m = ((v1 - v0) / cell).ceil().max(2.0) as usize;
    let step = Vec2::new((u1 - u0) / n as f32, (v1 - v0) / m as f32);
    let at = |i: usize, j: usize| Vec2::new(u0 + i as f32 * step.x, v0 + j as f32 * step.y);
    let h: Vec<f32> = (0..(n + 1) * (m + 1))
        .map(|k| height(at(k % (n + 1), k / (n + 1))))
        .collect();
    let peak = h.iter().copied().fold(0.01, f32::max);
    let get = |i: usize, j: usize| h[j.min(m) * (n + 1) + i.min(n)].max(0.0);
    let mut made = vec![u32::MAX; h.len()];
    let mut idx = Vec::new();
    for j in 0..m {
        for i in 0..n {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            if corners.iter().all(|&(i, j)| get(i, j) <= 0.0) {
                continue;
            }
            let q = corners.map(|(i, j)| {
                let k = j * (n + 1) + i;
                if made[k] == u32::MAX {
                    let dx = (get(i + 1, j) - get(i.saturating_sub(1), j)) / (2.0 * step.x);
                    let dy = (get(i, j + 1) - get(i, j.saturating_sub(1))) / (2.0 * step.y);
                    let normal = (f.n - f.r * dx - f.up * dy).normalize_or(Vec3::Z);
                    // Hollows next to higher stone see less sky.
                    let around = [(-2, 0), (2, 0), (0, -2), (0, 2)]
                        .iter()
                        .map(|&(a, c): &(isize, isize)| {
                            get(i.saturating_add_signed(a), j.saturating_add_signed(c))
                        })
                        .sum::<f32>()
                        / 4.0;
                    let hollow = ((around - get(i, j)) / peak * 2.4).clamp(-0.12, 0.6);
                    let p = at(i, j);
                    let out = if h[k] > 0.0 { d + h[k] } else { d - 0.01 };
                    made[k] = b.vertex(
                        f.at(p.x, p.y, out),
                        normal,
                        f.r.extend(1.0),
                        p,
                        shade(s.color, 0.92 - hollow),
                    );
                }
                made[k]
            });
            idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
    }
    b.indices(s.mat, &idx);
}

/// Ellipse rounded like a cushion.
pub fn dome(p: Vec2, c: Vec2, r: Vec2, h: f32) -> f32 {
    let q = 1.0 - ((p - c) / r).length_squared();
    if q > 0.0 { h * q.sqrt() } else { 0.0 }
}

/// Flat-topped ellipse with a round edge `t` wide.
pub fn plate(p: Vec2, c: Vec2, r: Vec2, h: f32, t: f32) -> f32 {
    let q = (1.0 - ((p - c) / r).length()) * r.min_element();
    if q <= 0.0 {
        0.0
    } else {
        let k = (q / t).min(1.0);
        h * (k * (2.0 - k)).sqrt()
    }
}

/// Half-round bar from `a` to `b`, tapering from `ra` to `rb`.
pub fn bar(p: Vec2, a: Vec2, b: Vec2, [ra, rb]: [f32; 2], h: f32) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    let r = ra + (rb - ra) * t;
    let q = p.distance(a + d * t) / r;
    if q < 1.0 {
        h * (1.0 - q * q).sqrt() * (r / ra.max(rb))
    } else {
        0.0
    }
}

/// Half-round bar through points.
pub fn cord(p: Vec2, path: &[Vec2], r: f32, h: f32) -> f32 {
    path.windows(2)
        .map(|w| bar(p, w[0], w[1], [r, r], h))
        .fold(0.0, f32::max)
}

/// Spiral scroll about `c`.  `turn` is 1 or -1, and `phase` turns the tail.
pub fn volute(p: Vec2, c: Vec2, r: f32, h: f32, turn: f32, phase: f32) -> f32 {
    let q = p - c;
    let l = q.length();
    if l > r {
        return 0.0;
    }
    if l < r * 0.24 {
        return h * (0.75 + 0.45 * (1.0 - (l / (r * 0.24)).powi(2)).max(0.0).sqrt());
    }
    let a = (q.to_angle() * turn + phase) / TAU;
    // The band narrows by half with each turn.
    let t = ((l / r).ln() / 0.5f32.ln() + a).rem_euclid(1.0);
    let edge = ((1.0 - l / r) / 0.1).min(1.0);
    h * edge
        * (0.55 + 0.45 * (1.0 - (2.0 * t - 1.0).powi(4)).max(0.0) - 0.4 * (t < 0.13) as u8 as f32)
}

/// Pointed leaf from `a` to `b` with a midrib and `n` lobes.
pub fn leaf(p: Vec2, a: Vec2, b: Vec2, w: f32, h: f32, n: f32) -> f32 {
    let d = b - a;
    let l = d.length();
    let x = d / l;
    let q = p - a;
    let (t, s) = (q.dot(x) / l, q.dot(x.perp()));
    if !(0.0..1.0).contains(&t) {
        return 0.0;
    }
    let lobes = 1.0 - 0.16 * (n * PI * t - s.abs() / w * 2.0).cos().abs();
    let half = w * (PI * t.powf(0.75)).sin().max(0.0).powf(0.7) * lobes;
    let k = s.abs() / half.max(1e-4);
    if k >= 1.0 {
        return 0.0;
    }
    h * (1.0 - k * k).sqrt() * (0.72 + 0.28 * (1.0 - (-(s / w * 9.0).powi(2)).exp()))
}

/// Shell that fans upward from `c`, or downward for a negative `r.y`.
pub fn shell(p: Vec2, c: Vec2, r: Vec2, h: f32, ribs: f32) -> f32 {
    let q = (p - c) / r;
    let l = q.length();
    if q.y < -0.15 {
        return 0.0;
    }
    let a = q.x.atan2(q.y.max(0.0));
    let wave = (a * ribs).cos();
    let edge = 0.88 + 0.12 * wave.abs();
    if l >= edge {
        return 0.0;
    }
    h * (0.35 + 0.65 * l) * (0.65 + 0.35 * wave.abs().sqrt()) * ((edge - l) * 12.0).min(1.0)
}

/// Bound leaves around a roll of radius `r`, at distance `s` along and `x`
/// across.
pub fn garland(s: f32, x: f32, r: f32) -> f32 {
    let k = x / r;
    if k.abs() >= 1.0 {
        return 0.0;
    }
    let round = (1.0 - k * k).sqrt();
    let v = (s / r * 0.85 - k.abs() * 1.1).rem_euclid(1.0);
    let row = 0.72 + 0.28 * (1.0 - v) * (0.4 + 0.6 * (k * 5.0).cos().abs());
    r * round * row
}

/// Bell-shaped flower hanging from `top`.
pub fn bell(p: Vec2, top: Vec2, l: f32, h: f32) -> f32 {
    let q = Vec2::new(p.x - top.x, top.y - p.y) / l;
    if !(0.0..1.0).contains(&q.y) {
        return 0.0;
    }
    let half = 0.1 + 0.34 * q.y.powf(1.6) * (1.0 - 0.2 * (q.x * 22.0).cos().abs() * q.y);
    let k = q.x.abs() / half;
    if k < 1.0 {
        h * (1.0 - k * k).sqrt() * (0.75 + 0.25 * (q.x * 26.0).cos().abs())
    } else {
        0.0
    }
}

/// Raised numerals 0 to 9 of height 1, with the lower left at the origin.
/// Width is 0.62.
pub fn numeral(p: Vec2, digit: char, t: f32) -> f32 {
    let ring = |c: Vec2, r: Vec2| {
        let q = (p - c) / r;
        let l = q.length();
        (l - 1.0).abs() * r.min_element() * (1.0 + 0.0 * l)
    };
    let line = |a: [f32; 2], b: [f32; 2]| {
        let (a, b) = (Vec2::from(a), Vec2::from(b));
        let d = b - a;
        let k = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        p.distance(a + d * k)
    };
    let l = match digit {
        '1' => line([0.32, 0.04], [0.32, 0.96])
            .min(line([0.32, 0.96], [0.14, 0.8]))
            .min(line([0.14, 0.04], [0.5, 0.04])),
        '8' => ring(Vec2::new(0.31, 0.72), Vec2::new(0.2, 0.22))
            .min(ring(Vec2::new(0.31, 0.28), Vec2::new(0.25, 0.25))),
        '0' => ring(Vec2::new(0.31, 0.5), Vec2::new(0.25, 0.46)),
        '9' => ring(Vec2::new(0.31, 0.68), Vec2::new(0.24, 0.27))
            .min(line([0.55, 0.68], [0.4, 0.1]))
            .min(line([0.4, 0.1], [0.14, 0.06])),
        '4' => line([0.44, 0.04], [0.44, 0.96])
            .min(line([0.44, 0.96], [0.06, 0.34]))
            .min(line([0.06, 0.34], [0.6, 0.34])),
        _ => 1.0,
    };
    ((t - l) / t * 2.0).clamp(0.0, 1.0)
}
