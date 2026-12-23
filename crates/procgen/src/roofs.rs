//! Flat and pitched roofs over arbitrary footprints.

use glam::{Vec2, Vec2Swizzles, Vec3};
use rtd_core::world::Polygon;
use rtd_render::Surface;

use crate::facades::Detail;
use crate::kit::{
    Builder, Frame, Rng, Skin, area, bounding_box, centroid, contains, edge_distance, inset, rgb,
    ring, skip,
};
use crate::palette::Palette;

/// Rectangle in plan.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub center: Vec2,
    /// Unit vector along the first half size.
    pub axis: Vec2,
    pub half: Vec2,
}

impl Rect {
    pub fn at(&self, x: f32, y: f32) -> Vec2 {
        self.center + self.axis * x + self.axis.perp() * y
    }

    pub fn corners(&self) -> [Vec2; 4] {
        let h = self.half;
        [(-h.x, -h.y), (h.x, -h.y), (h.x, h.y), (-h.x, h.y)].map(|(x, y)| self.at(x, y))
    }

    /// Turned so that `axis` runs along the longer side.
    pub fn along(self) -> Self {
        if self.half.x >= self.half.y {
            self
        } else {
            self.turned()
        }
    }

    pub fn turned(self) -> Self {
        Self {
            axis: self.axis.perp(),
            half: self.half.yx(),
            ..self
        }
    }
}

/// Covers a footprint made of right angles with a few overlapping
/// rectangles, largest first.  `None` when the shape does not fit.
pub fn cover(outer: &[Vec2]) -> Option<Vec<Rect>> {
    let (c, x, half) = bounding_box(outer);
    let y = x.perp();
    let local: Vec<Vec2> = outer
        .iter()
        .map(|p| Vec2::new((*p - c).dot(x), (*p - c).dot(y)))
        .collect();
    let lines = |v: Vec<f32>| {
        let mut v = v;
        v.sort_by(f32::total_cmp);
        let mut out: Vec<f32> = Vec::new();
        for a in v {
            if out.last().is_none_or(|l| a - l > 0.7) {
                out.push(a);
            }
        }
        out
    };
    let xs = lines(local.iter().map(|p| p.x).collect());
    let ys = lines(local.iter().map(|p| p.y).collect());
    if xs.len() < 2 || ys.len() < 2 || xs.len() * ys.len() > 400 {
        return None;
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let size = |i: usize, j: usize| (xs[i + 1] - xs[i]) * (ys[j + 1] - ys[j]);
    let inside: Vec<bool> = (0..nx * ny)
        .map(|k| {
            let (i, j) = (k % nx, k / nx);
            contains(
                &local,
                Vec2::new((xs[i] + xs[i + 1]) / 2.0, (ys[j] + ys[j + 1]) / 2.0),
            )
        })
        .collect();
    let total: f32 = (0..nx * ny)
        .filter(|&k| inside[k])
        .map(|k| size(k % nx, k / nx))
        .sum();
    let real = area(outer);
    let (mut square, mut around) = (0.0, 0.0);
    for i in 0..local.len() {
        let e = local[(i + 1) % local.len()] - local[i];
        around += e.length();
        if e.x.abs().min(e.y.abs()) < 0.12 * e.length() {
            square += e.length();
        }
    }
    if total < real * 0.85 || total > real * 1.18 || square < 0.8 * around {
        // Not made of right angles; a box may still be close enough.
        return (real > 4.0 * half.x * half.y * 0.8).then(|| {
            vec![Rect {
                center: c,
                axis: x,
                half,
            }]
        });
    }
    let mut open = inside.clone();
    let mut out = Vec::new();
    let mut left = total;
    while left > total * 0.04 && out.len() < 7 {
        let mut best: (f32, [usize; 4]) = (0.0, [0; 4]);
        for i0 in 0..nx {
            for j0 in 0..ny {
                let mut wide = nx;
                for j1 in j0..ny {
                    let run = (i0..wide).take_while(|&i| inside[j1 * nx + i]).count();
                    wide = i0 + run;
                    if run == 0 {
                        break;
                    }
                    let (mut gain, mut full) = (0.0, 0.0);
                    for j in j0..=j1 {
                        for i in i0..wide {
                            full += size(i, j);
                            if open[j * nx + i] {
                                gain += size(i, j);
                            }
                        }
                    }
                    let score = gain + full * 0.15;
                    if gain > 0.0 && score > best.0 {
                        best = (score, [i0, wide, j0, j1 + 1]);
                    }
                }
            }
        }
        let [i0, i1, j0, j1] = best.1;
        if best.0 <= 0.0 {
            break;
        }
        for j in j0..j1 {
            for i in i0..i1 {
                if std::mem::take(&mut open[j * nx + i]) {
                    left -= size(i, j);
                }
            }
        }
        let (lo, hi) = (Vec2::new(xs[i0], ys[j0]), Vec2::new(xs[i1], ys[j1]));
        let m = (lo + hi) / 2.0;
        let r = Rect {
            center: c + x * m.x + y * m.y,
            axis: x,
            half: (hi - lo) / 2.0,
        };
        if r.half.min_element() > 0.6 {
            out.push(r);
        }
    }
    (!out.is_empty()).then_some(out)
}

#[derive(Clone, Copy, Debug)]
pub struct Pitched {
    pub roof: Skin,
    /// Triangular walls under the gables.
    pub gable: Skin,
    pub trim: Skin,
    /// Rise over run.
    pub pitch: f32,
    pub overhang: f32,
    pub hip: bool,
}

/// One gabled or hipped roof, with the ridge along `r.axis`.  Returns the
/// ridge height.
pub fn pitched(b: &mut Builder, r: &Rect, eave: f32, s: &Pitched, detail: Detail) -> f32 {
    let (hx, hy) = (r.half.x, r.half.y);
    let o = s.overhang;
    let rise = hy * s.pitch;
    let ridge = eave + rise;
    let low = eave - o * s.pitch;
    let near = detail == Detail::Near;
    let p = |x: f32, y: f32, z: f32| r.at(x, y).extend(z);
    let thick = 0.16;
    if s.hip {
        let run = (hx - hy).max(0.0);
        let slope = |b: &mut Builder, c: [Vec3; 4]| {
            let along = c[0].distance(c[1]);
            let up = ((c[3] + c[2]) / 2.0).distance((c[0] + c[1]) / 2.0);
            let top = c[2].distance(c[3]);
            let m = along / 2.0;
            let uv = [
                Vec2::ZERO,
                Vec2::new(along, 0.0),
                Vec2::new(m + top / 2.0, up),
                Vec2::new(m - top / 2.0, up),
            ];
            b.quad_uv(s.roof, c, uv);
        };
        let (ex, ey) = (hx + o, hy + o);
        let c = [
            p(-ex, -ey, low),
            p(ex, -ey, low),
            p(ex, ey, low),
            p(-ex, ey, low),
        ];
        let (a, z) = (p(-run, 0.0, ridge), p(run, 0.0, ridge));
        slope(b, [c[0], c[1], z, a]);
        slope(b, [c[2], c[3], a, z]);
        slope(b, [c[1], c[2], z, z]);
        slope(b, [c[3], c[0], a, a]);
        if near {
            eaves(b, r, Vec2::new(ex, ey), low, thick, s.trim);
        }
        return ridge;
    }
    let ex = hx + o * 0.7;
    let len = (hy + o) * (1.0 + s.pitch * s.pitch).sqrt();
    let uv = [
        Vec2::ZERO,
        Vec2::new(2.0 * ex, 0.0),
        Vec2::new(2.0 * ex, len),
        Vec2::new(0.0, len),
    ];
    let y = hy + o;
    b.quad_uv(
        s.roof,
        [
            p(-ex, -y, low),
            p(ex, -y, low),
            p(ex, 0.0, ridge),
            p(-ex, 0.0, ridge),
        ],
        uv,
    );
    b.quad_uv(
        s.roof,
        [
            p(ex, y, low),
            p(-ex, y, low),
            p(-ex, 0.0, ridge),
            p(ex, 0.0, ridge),
        ],
        uv,
    );
    for side in [-1.0f32, 1.0] {
        let x = hx * side;
        let (l, m) = (p(x, -hy * side, eave), p(x, hy * side, eave));
        b.tri(s.gable, [l, m, p(x, 0.0, ridge)]);
        if near {
            // Rake boards and the underside of the overhang.
            let out = ex * side;
            for k in [-1.0f32, 1.0] {
                let (e, t) = (p(out, y * k, low), p(out, 0.0, ridge));
                let d = Vec3::Z * thick;
                let q = if k * side < 0.0 {
                    [e - d, t - d, t, e]
                } else {
                    [t - d, e - d, e, t]
                };
                b.quad(s.trim, q);
                let (ie, it) = (p(x, y * k, low) - d * 0.3, p(x, 0.0, ridge) - d * 0.3);
                let (oe, ot) = (e - d * 0.3, t - d * 0.3);
                let q = if k * side < 0.0 {
                    [oe, ie, it, ot]
                } else {
                    [ie, oe, ot, it]
                };
                b.shaded(130, |b| b.quad(s.trim.shaded(0.85), q));
            }
        }
    }
    if near {
        for k in [-1.0f32, 1.0] {
            let (a, z) = (p(-ex * k, -y * k, low), p(ex * k, -y * k, low));
            let d = Vec3::Z * thick;
            b.quad(s.trim, [a - d, z - d, z, a]);
            let (ia, iz) = (p(-ex * k, -hy * k, low), p(ex * k, -hy * k, low));
            b.shaded(130, |b| {
                b.quad(s.trim.shaded(0.85), [ia - d, iz - d, z - d, a - d])
            });
        }
    }
    ridge
}

fn eaves(b: &mut Builder, r: &Rect, e: Vec2, z: f32, thick: f32, s: Skin) {
    let outer = Rect { half: e, ..*r }.corners();
    let inner = r.corners();
    b.band(s, &outer, z - thick, z);
    b.shaded(130, |b| {
        for i in 0..4 {
            let j = (i + 1) % 4;
            b.quad(
                s.shaded(0.85),
                [inner[i], inner[j], outer[j], outer[i]].map(|p| p.extend(z - thick)),
            );
        }
    });
}

#[derive(Clone, Copy, Debug)]
pub struct Flat {
    pub deck: Skin,
    /// Inside of the parapet.
    pub parapet: Skin,
    pub cap: Skin,
    /// Height of the parapet above the deck.
    pub rise: f32,
    /// Coping width, and how far the coping sticks out.
    pub width: f32,
    pub lip: f32,
}

/// Roof deck below a parapet whose top is at `top`.
pub fn flat(b: &mut Builder, poly: &Polygon, top: f32, s: &Flat, detail: Detail) {
    if detail == Detail::Far || s.rise < 0.05 {
        b.floor(s.deck, poly, top, true);
        return;
    }
    b.floor(s.deck, poly, top - s.rise, true);
    for r in std::iter::once(&poly.outer).chain(&poly.holes) {
        let outer = ring(r);
        let inner = inset(&outer, s.width);
        let lip = inset(&outer, -s.lip);
        let n = outer.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let (z0, z1) = (top - s.rise, top);
            b.quad(
                s.parapet,
                [
                    inner[j].extend(z0),
                    inner[i].extend(z0),
                    inner[i].extend(z1),
                    inner[j].extend(z1),
                ],
            );
            b.quad(
                s.cap,
                [lip[i], lip[j], inner[j], inner[i]].map(|p| p.extend(z1)),
            );
            if detail == Detail::Near && s.lip > 0.0 {
                let f = Frame::wall(lip[i].extend(0.0), lip[j].extend(0.0));
                b.rect(s.cap, &f, 0.0, lip[i].distance(lip[j]), z1 - 0.12, z1, 0.0);
            }
        }
    }
}

/// Air handlers, vents, and hatches on a flat roof.
pub fn equipment(
    b: &mut Builder,
    p: &Palette,
    outer: &[Vec2],
    deck: f32,
    rng: &mut Rng,
    detail: Detail,
) {
    if detail == Detail::Far {
        return;
    }
    let size = area(outer);
    let (_, axis, half) = bounding_box(outer);
    let c = centroid(outer);
    let heading = axis.y.atan2(axis.x);
    let count = (size / 260.0).round().clamp(1.0, 14.0) as usize;
    let near = detail == Detail::Near;
    let mut spots: Vec<(Vec2, f32)> = Vec::new();
    let mut place = |rng: &mut Rng, r: f32| {
        for _ in 0..8 {
            let q =
                c + axis * rng.range(-half.x, half.x) + axis.perp() * rng.range(-half.y, half.y);
            if contains(outer, q)
                && edge_distance(outer, q) > r + 1.0
                && spots.iter().all(|s| s.0.distance(q) > s.1 + r + 0.5)
            {
                spots.push((q, r));
                return Some(q);
            }
        }
        None
    };
    let steel = Skin::new(Surface::MetalPainted.into(), rgb(0xb9bbb6));
    let dark = Skin::new(p.matte, rgb(0x3b3d3e));
    for _ in 0..count {
        let big = rng.chance(0.55);
        let (w, l, h) = if big {
            (
                rng.range(1.1, 1.9),
                rng.range(1.6, 3.6),
                rng.range(1.0, 1.7),
            )
        } else {
            (0.45, 0.5, 0.8)
        };
        let Some(q) = place(rng, w.max(l) / 1.4) else {
            continue;
        };
        let f = Frame::facing(q.extend(deck), heading);
        let s = steel.shaded(rng.range(0.75, 1.05));
        b.bar(s, &f, -w / 2.0, w / 2.0, 0.2, 0.2 + h, -l / 2.0, l / 2.0, 0);
        if !near {
            continue;
        }
        b.bar(
            dark,
            &f,
            -w / 2.0 + 0.1,
            w / 2.0 - 0.1,
            0.0,
            0.2,
            -l / 2.0,
            l / 2.0,
            skip::CAPS,
        );
        if big {
            // Condenser fan and a louvered end.
            let top = f.at(0.0, 0.2 + h, -l / 4.0);
            b.tube(
                dark,
                top,
                top + Vec3::Z * 0.12,
                w * 0.36,
                w * 0.36,
                12,
                true,
            );
            b.rect(dark, &f, -w * 0.4, w * 0.4, 0.35, h, l / 2.0 + 0.004);
        }
    }
    if near {
        for _ in 0..(count / 2 + 1) {
            if let Some(q) = place(rng, 0.2) {
                let a = q.extend(deck);
                b.tube(
                    steel,
                    a,
                    a + Vec3::Z * rng.range(0.4, 0.9),
                    0.07,
                    0.07,
                    6,
                    true,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_l_shape_needs_two_rectangles() {
        let turn = Vec2::from_angle(0.4);
        let r: Vec<Vec2> = [
            (0., 0.),
            (14., 0.),
            (14., 6.),
            (7., 6.),
            (7., 15.),
            (0., 15.),
        ]
        .map(|p| turn.rotate(Vec2::from(p)))
        .to_vec();
        let c = cover(&r).unwrap();
        assert_eq!(c.len(), 2);
        let widest = c
            .iter()
            .map(|r| r.half.x * r.half.y * 4.0)
            .fold(0.0, f32::max);
        assert!((widest - 105.0).abs() < 1.0, "{widest}");
        for rect in &c {
            assert!(contains(&r, rect.center));
        }
    }

    #[test]
    fn a_circle_has_no_cover() {
        let r: Vec<Vec2> = (0..24)
            .map(|i| Vec2::from_angle(i as f32 / 24.0 * std::f32::consts::TAU) * 9.0)
            .collect();
        assert!(cover(&r).is_none_or(|c| c.len() == 1));
    }
}
