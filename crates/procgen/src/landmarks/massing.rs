//! Surveyed volumes: footprints between two heights, with shaped roofs.

use glam::{Vec2, Vec3};
use rtd_core::world::Polygon;
use serde::Deserialize;

use super::style::{Finish, Materials};
use crate::facades::Detail;
use crate::kit::{self, Builder, Frame, Skin, triangulate};
use crate::palette::Palette;

/// Walls start below the ground, so that slopes do not open gaps.
const SKIRT: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoofShape {
    #[default]
    Flat,
    Gabled,
    Hipped,
    /// Rises to a point over the centroid.
    Pyramidal,
    Dome,
    Onion,
    /// Barrel vault along the long axis.
    Round,
    /// One slope, falling toward `direction`.
    Skillion,
}

/// Lengths are centimeters from the landmark's position.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Name of a finish in the landmark's entry.
    pub finish: String,
    /// Bottom and top above the ground; the top includes the roof.
    pub z: [i32; 2],
    #[serde(default)]
    pub roof: RoofShape,
    #[serde(default)]
    pub rise: i32,
    /// Degrees clockwise from north.
    pub direction: Option<f32>,
    /// Counterclockwise x, y pairs.
    pub ring: Vec<i32>,
    #[serde(default)]
    pub holes: Vec<Vec<i32>>,
}

/// Ground on which the landmark replaces ordinary buildings.
#[derive(Clone, Debug, Deserialize)]
pub struct Site {
    pub osm: String,
    pub ring: Vec<i32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Massing {
    pub part: Vec<Part>,
    pub site: Vec<Site>,
    /// Center lines, e.g., of coaster tracks and bridge decks.
    pub trace: Vec<Site>,
}

pub fn points(cm: &[i32]) -> Vec<Vec2> {
    cm.as_chunks::<2>()
        .0
        .iter()
        .map(|p| Vec2::new(p[0] as f32, p[1] as f32) / 100.0)
        .collect()
}

impl Part {
    pub fn new(ring: &[Vec2], [z0, z1]: [f32; 2], roof: RoofShape, rise: f32) -> Self {
        let cm = |v: f32| (v * 100.0).round() as i32;
        Self {
            finish: String::new(),
            z: [cm(z0), cm(z1)],
            roof,
            rise: cm(rise),
            direction: None,
            ring: ring.iter().flat_map(|p| [cm(p.x), cm(p.y)]).collect(),
            holes: Vec::new(),
        }
    }

    pub fn outline(&self) -> Vec<Vec2> {
        points(&self.ring)
    }

    pub fn polygon(&self) -> Polygon {
        let ring = |r: &[i32]| points(r).iter().map(|p| p.to_array()).collect();
        Polygon {
            outer: ring(&self.ring),
            holes: self.holes.iter().map(|h| ring(h)).collect(),
        }
    }

    pub fn bottom(&self) -> f32 {
        self.z[0] as f32 / 100.0
    }

    pub fn top(&self) -> f32 {
        self.z[1] as f32 / 100.0
    }

    pub fn eave(&self) -> f32 {
        (self.z[1] - self.rise) as f32 / 100.0
    }

    pub fn draw(&self, b: &mut Builder, p: &Palette, m: &Materials, fin: &Finish, detail: Detail) {
        let poly = self.polygon();
        let (z0, z1) = (self.bottom(), self.eave().max(self.bottom()));
        walls(b, p, m, fin, &poly, z0, z1, detail);
        let roof = fin.roof_skin(m);
        let flat = self.roof == RoofShape::Flat || self.rise <= 0;
        if flat {
            let ring = kit::ring(&poly.outer);
            let parapet = poly.holes.is_empty() && z1 - z0 > 3.0 && kit::area(&ring) > 80.0;
            match (parapet, detail) {
                (true, Detail::Near) => parapet_roof(b, fin.skin(m), roof, &ring, z1),
                // Distant models cast the shadows which fall on near ones, so
                // the roof keeps the same height.
                (true, _) => b.floor(roof, &poly, z1 - PARAPET, true),
                _ => b.floor(roof, &poly, z1, true),
            }
        } else {
            self.shaped(b, m, fin, &poly, z1);
        }
        if z0 > 0.3 && detail != Detail::Far {
            b.shaded(120, |b| b.floor(fin.skin(m), &poly, z0, false));
        }
    }

    fn shaped(&self, b: &mut Builder, m: &Materials, fin: &Finish, poly: &Polygon, eave: f32) {
        let ring = kit::ring(&poly.outer);
        let rise = self.rise as f32 / 100.0;
        let roof = match &fin.roof {
            Some(_) => fin.roof_skin(m),
            None => fin.skin(m),
        };
        let (c, axis, half) = kit::bounding_box(&ring);
        let across = axis.perp();
        // Height above the eave is the lowest of these planes.
        let plane = |n: Vec2, at: Vec2, h: f32| Plane {
            n,
            c: h - n.dot(at),
        };
        let mut planes = Vec::new();
        match self.roof {
            RoofShape::Flat => return,
            RoofShape::Pyramidal => {
                profile(b, roof, &ring, eave, &[(1.0, 0.0), (0.0, rise)]);
                return;
            }
            RoofShape::Dome | RoofShape::Onion => {
                let steps = 9;
                let shape: Vec<(f32, f32)> = (0..=steps)
                    .map(|i| {
                        let t = i as f32 / steps as f32;
                        if self.roof == RoofShape::Onion {
                            let bulge = 1.0 + 0.35 * (t * 5.0).sin().max(0.0) * (1.0 - t);
                            ((1.0 - t * t) * bulge, t * rise)
                        } else {
                            let (s, c) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
                            (c, s * rise)
                        }
                    })
                    .collect();
                profile(b, roof, &ring, eave, &shape);
                return;
            }
            RoofShape::Gabled => {
                for s in [across, -across] {
                    planes.push(plane(-s * rise / half.y, c + s * half.y, 0.0));
                }
            }
            RoofShape::Hipped => {
                for s in [across, -across] {
                    planes.push(plane(-s * rise / half.y, c + s * half.y, 0.0));
                }
                for s in [axis, -axis] {
                    planes.push(plane(-s * rise / half.y, c + s * half.x, 0.0));
                }
            }
            RoofShape::Round => {
                let n = 8;
                let at = |i: usize| {
                    let (s, c) = (i as f32 / n as f32 * std::f32::consts::PI).sin_cos();
                    (-c * half.y, s * rise)
                };
                for i in 0..n {
                    let ((y0, h0), (y1, h1)) = (at(i), at(i + 1));
                    let slope = (h1 - h0) / (y1 - y0);
                    planes.push(plane(across * slope, c + across * y0, h0));
                }
            }
            RoofShape::Skillion => {
                let to = self
                    .direction
                    .map(|d| Vec2::from_angle(std::f32::consts::FRAC_PI_2 - d.to_radians()))
                    .unwrap_or(across);
                let reach = ring.iter().map(|p| p.dot(to)).fold(f32::MIN, f32::max);
                let back = ring.iter().map(|p| p.dot(to)).fold(f32::MAX, f32::min);
                let n = -to * rise / (reach - back).max(0.1);
                planes.push(plane(n, to * reach, 0.0));
            }
        }
        roof_planes(b, roof, fin.skin(m), &ring, eave, &planes);
    }
}

/// `height = n . p + c`.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub n: Vec2,
    pub c: f32,
}

impl Plane {
    fn at(&self, p: Vec2) -> f32 {
        self.n.dot(p) + self.c
    }
}

/// Concave roof whose height above `eave` is the least of the planes, with
/// walls filled up to the roof.
pub fn roof_planes(
    b: &mut Builder,
    roof: Skin,
    wall: Skin,
    ring: &[Vec2],
    eave: f32,
    planes: &[Plane],
) {
    for (i, pl) in planes.iter().enumerate() {
        let mut piece = ring.to_vec();
        for (j, other) in planes.iter().enumerate() {
            if i != j {
                piece = clip(&piece, other.n - pl.n, other.c - pl.c);
            }
        }
        if piece.len() >= 3 && kit::area(&piece) > 0.02 {
            let poly = kit::polygon(&piece);
            b.sloped(roof, &poly, |p| eave + pl.at(p), true);
        }
    }
    let height = |p: Vec2| planes.iter().map(|q| q.at(p)).fold(f32::MAX, f32::min);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        // Break the wall wherever the roof changes slope along the edge.
        let mut cuts = vec![0.0, 1.0];
        for (j, p) in planes.iter().enumerate() {
            for q in &planes[j + 1..] {
                let (d0, d1) = (p.at(a) - q.at(a), p.at(z) - q.at(z));
                if d0 * d1 < 0.0 {
                    cuts.push(d0 / (d0 - d1));
                }
            }
        }
        cuts.sort_by(f32::total_cmp);
        for w in cuts.windows(2) {
            let (p, q) = (a.lerp(z, w[0]), a.lerp(z, w[1]));
            let (hp, hq) = (height(p).max(0.0), height(q).max(0.0));
            if p.distance(q) > 0.01 && hp.max(hq) > 0.02 {
                b.quad(
                    wall,
                    [
                        p.extend(eave),
                        q.extend(eave),
                        q.extend(eave + hq),
                        p.extend(eave + hp),
                    ],
                );
            }
        }
    }
}

/// Keeps the part of a polygon where `n . p + c >= 0`.
pub fn clip(ring: &[Vec2], n: Vec2, c: f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(ring.len() + 2);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (da, db) = (n.dot(a) + c, n.dot(b) + c);
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    out
}

/// Shrinks a ring toward the centroid along `(scale, height)` steps, with
/// smooth shading along nearly straight or curved outlines.
pub fn profile(b: &mut Builder, s: Skin, ring: &[Vec2], base: f32, shape: &[(f32, f32)]) {
    let c = kit::centroid(ring);
    let n = ring.len();
    let smooth = n >= 10;
    let normal = |i: usize, k: usize| {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        let out = -(q - p).perp().normalize_or(Vec2::X);
        let (a, z) = (
            shape[k.saturating_sub(1)],
            shape[(k + 1).min(shape.len() - 1)],
        );
        let r = (p.midpoint(q) - c).dot(out).max(0.01);
        Vec3::new(out.x * (z.1 - a.1), out.y * (z.1 - a.1), (a.0 - z.0) * r).normalize_or(Vec3::Z)
    };
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        let t = (q - p).normalize_or(Vec2::X).extend(0.0).extend(1.0);
        let w = p.distance(q);
        let mut along = 0.0;
        let mut last: Option<[u32; 2]> = None;
        for (k, &(r, h)) in shape.iter().enumerate() {
            if k > 0 {
                let (pr, ph) = shape[k - 1];
                along += Vec2::new((r - pr) * (p - c).length(), h - ph).length();
            }
            let face = normal(i, k);
            let (np, nq) = if smooth {
                (
                    (face + normal((i + n - 1) % n, k)).normalize_or(face),
                    (face + normal((i + 1) % n, k)).normalize_or(face),
                )
            } else {
                (face, face)
            };
            let at = |v: Vec2| (c + (v - c) * r).extend(base + h);
            let v = [
                b.vertex(at(p), np, t, Vec2::new(0.0, along), s.color),
                b.vertex(at(q), nq, t, Vec2::new(w, along), s.color),
            ];
            if let Some(l) = last {
                b.indices(s.mat, &[l[0], l[1], v[1], l[0], v[1], v[0]]);
            }
            last = Some(v);
        }
    }
}

/// Walls around a polygon, with the finish's windows.
#[allow(clippy::too_many_arguments)]
pub fn walls(
    b: &mut Builder,
    p: &Palette,
    m: &Materials,
    fin: &Finish,
    poly: &Polygon,
    z0: f32,
    z1: f32,
    detail: Detail,
) {
    if z1 - z0 < 0.01 {
        return;
    }
    for r in std::iter::once(&poly.outer).chain(&poly.holes) {
        for i in 0..r.len() {
            let (a, z) = (Vec2::from(r[i]), Vec2::from(r[(i + 1) % r.len()]));
            let w = a.distance(z);
            if w < 0.02 {
                continue;
            }
            let f = Frame::wall(a.extend(0.0), z.extend(0.0));
            fin.wall(b, p, m, &f, [0.0, w], [z0, z1], detail);
            if z0 < 0.3 {
                b.rect(fin.skin(m), &f, 0.0, w, z0 - SKIRT, z0, 0.0);
            }
        }
    }
}

/// Height of the low wall around a flat roof.
const PARAPET: f32 = 0.8;

/// Flat roof behind a low wall.
pub fn parapet_roof(b: &mut Builder, wall: Skin, roof: Skin, ring: &[Vec2], top: f32) {
    let inner = kit::inset(ring, 0.35);
    let deck = top - PARAPET;
    let n = ring.len();
    for i in 0..n {
        let j = (i + 1) % n;
        b.quad(
            wall,
            [
                ring[i].extend(top),
                ring[j].extend(top),
                inner[j].extend(top),
                inner[i].extend(top),
            ],
        );
        b.quad(
            wall,
            [
                inner[i].extend(top),
                inner[j].extend(top),
                inner[j].extend(deck),
                inner[i].extend(deck),
            ],
        );
    }
    let (pts, idx) = triangulate(&kit::polygon(&inner));
    let base: Vec<u32> = pts
        .iter()
        .map(|q| b.vertex(q.extend(deck), Vec3::Z, Vec3::X.extend(1.0), *q, roof.color))
        .collect();
    let idx: Vec<u32> = idx.iter().map(|&i| base[i as usize]).collect();
    b.indices(roof.mat, &idx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtd_render::Surface;

    fn rectangle() -> Vec<Vec2> {
        [(-10., -4.), (10., -4.), (10., 4.), (-10., 4.)]
            .map(Vec2::from)
            .to_vec()
    }

    fn plan_area(b: Builder) -> f32 {
        let m = b.finish();
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.positions[i as usize].truncate());
                (b - a).perp_dot(c - a) / 2.0
            })
            .sum()
    }

    #[test]
    fn hipped_roof_covers_the_plan_and_peaks_at_the_ridge() {
        let part = Part {
            finish: String::new(),
            z: [0, 800],
            roof: RoofShape::Hipped,
            rise: 300,
            direction: None,
            ring: vec![-1000, -400, 1000, -400, 1000, 400, -1000, 400],
            holes: vec![],
        };
        let p = Palette::new(&Default::default());
        let m = Materials::new(p.uploader(), &p);
        let mut b = Builder::new();
        part.shaped(&mut b, &m, &Finish::default(), &part.polygon(), part.eave());
        assert!((plan_area(b.clone()) - 160.0).abs() < 0.1);
        assert!((b.finish().bounds().max.z - 8.0).abs() < 1e-3);
    }

    #[test]
    fn gable_walls_rise_to_the_ridge() {
        let mut b = Builder::new();
        let s = Skin::from(Surface::Stucco);
        let planes = [
            Plane {
                n: Vec2::new(0.0, -0.5),
                c: 2.0,
            },
            Plane {
                n: Vec2::new(0.0, 0.5),
                c: 2.0,
            },
        ];
        roof_planes(&mut b, s, s, &rectangle(), 5.0, &planes);
        let m = b.finish();
        let on_end = |p: &&Vec3| p.x == 10.0 && p.z > 6.99;
        assert!(m.positions.iter().filter(on_end).count() >= 2);
    }
}
