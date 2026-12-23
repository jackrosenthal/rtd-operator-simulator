//! Plane geometry helpers.

use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rstar::AABB;

pub fn left(v: DVec2) -> DVec2 {
    DVec2::new(-v.y, v.x)
}

pub fn length(p: &[DVec2]) -> f64 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

pub fn cumulative(p: &[DVec2]) -> Vec<f64> {
    let mut d = 0.0;
    let mut out = Vec::with_capacity(p.len());
    for (i, q) in p.iter().enumerate() {
        if i > 0 {
            d += q.distance(p[i - 1]);
        }
        out.push(d);
    }
    out
}

/// Distance from `p` to segment `a`-`b`, and the parameter of the closest
/// point.
pub fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> (f64, f64) {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 > 0.0 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.distance(a + ab * t), t)
}

/// Where segments `a`-`b` and `c`-`d` cross, as parameters along each.
pub fn seg_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<(f64, f64)> {
    let (r, s) = (b - a, d - c);
    let den = r.perp_dot(s);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = (c - a).perp_dot(s) / den;
    let u = (c - a).perp_dot(r) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Interpolates a value given at increasing positions `xs`.
pub fn lerp_at(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let i = xs.partition_point(|&v| v < x).clamp(1, xs.len() - 1);
    let (x0, x1) = (xs[i - 1], xs[i]);
    let t = if x1 > x0 {
        ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ys[i - 1] + (ys[i] - ys[i - 1]) * t
}

/// Point and unit tangent at `s` meters along `p`.
pub fn point_at(p: &[DVec2], cum: &[f64], s: f64) -> (DVec2, DVec2) {
    let i = cum.partition_point(|&v| v < s).clamp(1, p.len() - 1);
    let l = cum[i] - cum[i - 1];
    let t = if l > 0.0 { (s - cum[i - 1]) / l } else { 0.0 };
    let d = p[i] - p[i - 1];
    (p[i - 1] + d * t.clamp(0.0, 1.0), d.normalize_or(DVec2::X))
}

pub fn signed_area(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| (ring[i] - ring[0]).perp_dot(ring[(i + 1) % n] - ring[0]))
        .sum::<f64>()
        / 2.0
}

pub fn bounds(p: impl Iterator<Item = DVec2>) -> (DVec2, DVec2) {
    p.fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

pub fn centroid(ring: &[DVec2]) -> DVec2 {
    let (mut c, mut a) = (DVec2::ZERO, 0.0);
    let o = ring[0];
    for i in 0..ring.len() {
        let (p, q) = (ring[i] - o, ring[(i + 1) % ring.len()] - o);
        let k = p.perp_dot(q);
        a += k;
        c += (p + q) * k;
    }
    if a.abs() < 1e-6 {
        return ring.iter().sum::<DVec2>() / ring.len() as f64;
    }
    o + c / (3.0 * a)
}

pub fn contains(ring: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Deterministic pseudorandom number in `0.0..1.0`.
pub fn hash01(a: i64, b: i64, salt: u64) -> f64 {
    let mut x = (a as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Drops vertices that stay within `tol_xy` and `tol_z` of the chord.
pub fn simplify(p: &[DVec3], tol_xy: f64, tol_z: f64, max_gap: f64) -> Vec<usize> {
    fn go(p: &[DVec3], a: usize, b: usize, txy: f64, tz: f64, gap: f64, keep: &mut [bool]) {
        if b <= a + 1 {
            return;
        }
        let (pa, pb) = (p[a], p[b]);
        let mut worst = (0.0, a);
        for (i, q) in p.iter().enumerate().take(b).skip(a + 1) {
            let (d, t) = seg_dist(q.truncate(), pa.truncate(), pb.truncate());
            let e = (d / txy).max((q.z - (pa.z + (pb.z - pa.z) * t)).abs() / tz);
            if e > worst.0 {
                worst = (e, i);
            }
        }
        let split = if worst.0 > 1.0 {
            worst.1
        } else if pa.distance(pb) > gap {
            (a + b) / 2
        } else {
            return;
        };
        keep[split] = true;
        go(p, a, split, txy, tz, gap, keep);
        go(p, split, b, txy, tz, gap, keep);
    }
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    go(p, 0, p.len() - 1, tol_xy, tol_z, max_gap, &mut keep);
    (0..p.len()).filter(|&i| keep[i]).collect()
}

/// Minimizes `sum w[i] (x[i] - t[i])^2 + sum k[i] (second difference at i)^2`
/// with the second difference taken over positions `s`.
pub fn smooth(s: &[f64], t: &[f64], w: &[f64], k: &[f64]) -> Vec<f64> {
    let n = s.len();
    // Bands of the symmetric matrix: diagonal, first, and second.
    let mut d0: Vec<f64> = w.iter().map(|w| w + 1e-9).collect();
    let mut d1 = vec![0.0; n];
    let mut d2 = vec![0.0; n];
    let mut x: Vec<f64> = (0..n).map(|i| d0[i] * t[i]).collect();
    for i in 1..n.saturating_sub(1) {
        let (h0, h1) = ((s[i] - s[i - 1]).max(0.05), (s[i + 1] - s[i]).max(0.05));
        let (a, c) = (1.0 / h0, 1.0 / h1);
        let b = -(a + c);
        let q = k[i] / ((h0 + h1) / 2.0);
        d0[i - 1] += q * a * a;
        d0[i] += q * b * b;
        d0[i + 1] += q * c * c;
        d1[i - 1] += q * a * b;
        d1[i] += q * b * c;
        d2[i - 1] += q * a * c;
    }
    // LDL^T factorization and solve.
    for i in 0..n {
        if i >= 1 {
            let l1 = d1[i - 1];
            if i >= 2 {
                let l2 = d2[i - 2];
                x[i] -= l2 * x[i - 2];
            }
            x[i] -= l1 * x[i - 1];
        }
        let p = d0[i];
        let (e1, e2) = (d1[i], d2[i]);
        if i + 1 < n {
            d0[i + 1] -= e1 * e1 / p;
            d1[i] = e1 / p;
            if i + 2 < n {
                d1[i + 1] -= e1 * e2 / p;
                d0[i + 2] -= e2 * e2 / p;
                d2[i] = e2 / p;
            }
        }
    }
    for i in 0..n {
        x[i] /= d0[i];
    }
    for i in (0..n).rev() {
        if i + 1 < n {
            x[i] -= d1[i] * x[i + 1];
        }
        if i + 2 < n {
            x[i] -= d2[i] * x[i + 2];
        }
    }
    x
}

/// A polyline segment in a spatial index.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: DVec2,
    pub b: DVec2,
    /// Polyline, and segment within the polyline.
    pub id: u32,
    pub i: u32,
}

impl Seg {
    pub fn envelope(&self) -> AABB<[f64; 2]> {
        AABB::from_corners(self.a.to_array(), self.b.to_array())
    }
}

/// Segments bucketed on a uniform grid.
pub struct SegIndex {
    segs: Vec<Seg>,
    /// Segment numbers by cell; `start[c]..start[c + 1]` are cell `c`'s.
    items: Vec<u32>,
    start: Vec<u32>,
    min: DVec2,
    size: (usize, usize),
    cell: f64,
}

impl SegIndex {
    fn new(segs: Vec<Seg>) -> Self {
        let (min, max) = segs.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), s| {
            (lo.min(s.a).min(s.b), hi.max(s.a).max(s.b))
        });
        let span = if segs.is_empty() {
            DVec2::ZERO
        } else {
            max - min
        };
        let cell = (span.x * span.y / (4.0 * segs.len() as f64 + 1.0))
            .sqrt()
            .clamp(24.0, 400.0);
        let size = ((span.x / cell) as usize + 1, (span.y / cell) as usize + 1);
        let mut out = Self {
            segs,
            items: vec![],
            start: vec![0; size.0 * size.1 + 1],
            min,
            size,
            cell,
        };
        let mut pairs: Vec<(u32, u32)> = out
            .segs
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, s)| {
                let (lo, hi) = (out.cell_of(s.a.min(s.b)), out.cell_of(s.a.max(s.b)));
                let w = out.size.0;
                (lo.1..=hi.1)
                    .flat_map(move |y| (lo.0..=hi.0).map(move |x| ((y * w + x) as u32, i as u32)))
            })
            .collect();
        pairs.par_sort_unstable();
        for (c, _) in &pairs {
            out.start[*c as usize + 1] += 1;
        }
        for i in 1..out.start.len() {
            out.start[i] += out.start[i - 1];
        }
        out.items = pairs.into_iter().map(|p| p.1).collect();
        out
    }

    fn cell_of(&self, p: DVec2) -> (usize, usize) {
        let c = ((p - self.min) / self.cell).max(DVec2::ZERO);
        (
            (c.x as usize).min(self.size.0 - 1),
            (c.y as usize).min(self.size.1 - 1),
        )
    }

    /// Segments whose bounding box touches the envelope.
    pub fn locate(&self, e: AABB<[f64; 2]>) -> impl Iterator<Item = &Seg> {
        let (lo, hi) = (DVec2::from(e.lower()), DVec2::from(e.upper()));
        let (c0, c1) = (self.cell_of(lo), self.cell_of(hi));
        (c0.1..=c1.1).flat_map(move |y| {
            (c0.0..=c1.0).flat_map(move |x| {
                let c = y * self.size.0 + x;
                let range = self.start[c] as usize..self.start[c + 1] as usize;
                self.items[range].iter().filter_map(move |&i| {
                    let s = &self.segs[i as usize];
                    let (a, b) = (s.a.min(s.b), s.a.max(s.b));
                    // A segment spanning cells counts once, in the cell at
                    // the low corner of the overlap.
                    (a.cmple(hi).all() && b.cmpge(lo).all() && self.cell_of(a.max(lo)) == (x, y))
                        .then_some(s)
                })
            })
        })
    }
}

pub fn index<'a>(lines: impl Iterator<Item = (u32, &'a [DVec2])>) -> SegIndex {
    let mut v = Vec::new();
    for (id, l) in lines {
        v.extend(l.windows(2).enumerate().map(|(i, w)| Seg {
            a: w[0],
            b: w[1],
            id,
            i: i as u32,
        }));
    }
    SegIndex::new(v)
}

pub fn around(p: DVec2, r: f64) -> AABB<[f64; 2]> {
    AABB::from_corners((p - r).to_array(), (p + r).to_array())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_spans_gaps_and_honors_pins() {
        let s: Vec<f64> = (0..101).map(|i| i as f64 * 10.0).collect();
        let t: Vec<f64> = s.iter().map(|s| 0.03 * s).collect();
        let w: Vec<f64> = (0..101)
            .map(|i| if (30..70).contains(&i) { 0.0 } else { 1.0 })
            .collect();
        let x = smooth(&s, &t, &w, &vec![1e5; 101]);
        for i in 0..101 {
            assert!((x[i] - t[i]).abs() < 1e-3, "{i}: {} {}", x[i], t[i]);
        }
        let mut w = w;
        let mut t = t;
        w[50] = 1e6;
        t[50] = 25.0;
        let x = smooth(&s, &t, &w, &vec![1e5; 101]);
        assert!((x[50] - 25.0).abs() < 0.01);
    }
}
