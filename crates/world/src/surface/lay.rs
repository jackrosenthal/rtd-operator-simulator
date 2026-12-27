//! Puts new ground in place of a part of a tile's surface.

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::EdgeIx;

use super::{Ground, Sheet, Triangle};

/// A flat piece of ground, with the road which owns the piece.
type Shape = (Vec<Vec3>, Ground, Option<EdgeIx>);

/// Ground between two lines, as places along `a` with the range of `v`.
pub(super) struct Strip {
    pub cuts: Vec<[f64; 3]>,
    /// Rows of triangles from side to side.
    pub rows: usize,
    pub ground: Ground,
    /// Whether the sides with less and more `v` show a face down to, or up
    /// to, what lies beside them.
    pub faces: [bool; 2],
    /// Whether the first and the last cut do, too.  Otherwise, they follow the
    /// ground which they meet.
    pub ends: bool,
}

/// Height of the sheet at `p` among `near`, or of the closest corner.
fn height(sheet: &Sheet, near: &[usize], p: Vec2) -> f32 {
    let mut closest = (f32::MAX, 0.0);
    for &i in near {
        let [a, b, c] = sheet.triangles[i].v.map(|i| sheet.positions[i as usize]);
        let (e1, e2, q) = ((b - a).truncate(), (c - a).truncate(), p - a.truncate());
        let det = e1.perp_dot(e2);
        if det > 1e-9 {
            let (u, v) = (q.perp_dot(e2) / det, e1.perp_dot(q) / det);
            if u >= -1e-3 && v >= -1e-3 && u + v <= 1.002 {
                return a.z + (b.z - a.z) * u + (c.z - a.z) * v;
            }
        }
        for v in [a, b, c] {
            let d = v.truncate().distance_squared(p);
            if d < closest.0 {
                closest = (d, v.z);
            }
        }
    }
    closest.1
}

/// Splits a convex shape along the line from `a` to `b`: left, and right.
fn split(shape: &[Vec3], a: Vec2, b: Vec2) -> [Vec<Vec3>; 2] {
    let d = (b - a).normalize_or_zero();
    let side = |p: Vec3| {
        let s = d.perp_dot(p.truncate() - a);
        if s.abs() < 1e-4 { 0.0 } else { s }
    };
    let mut out = [Vec::new(), Vec::new()];
    for (i, &p) in shape.iter().enumerate() {
        let q = shape[(i + 1) % shape.len()];
        let (s, t) = (side(p), side(q));
        if s >= 0.0 {
            out[0].push(p);
        }
        if s <= 0.0 {
            out[1].push(p);
        }
        if s * t < 0.0 {
            let m = p.lerp(q, s / (s - t));
            out[0].push(m);
            out[1].push(m);
        }
    }
    out.map(|v| if v.len() < 3 { Vec::new() } else { v })
}

/// Collects corners, and shares those at one place.
struct Corners<'a> {
    positions: &'a mut Vec<Vec3>,
    known: HashMap<[i32; 3], u32>,
}

impl Corners<'_> {
    fn at(&mut self, p: Vec3) -> u32 {
        let key = (p * 1000.0).round().as_ivec3().to_array();
        *self.known.entry(key).or_insert_with(|| {
            self.positions.push(p);
            self.positions.len() as u32 - 1
        })
    }
}

/// Puts a strip in place of the sheet's ground.  `place` turns places along the
/// strip into places on the tile, and `z` gives the height at a place, and takes
/// the height which the ground had there.
pub(super) fn lay(
    sheet: &mut Sheet,
    place: &dyn Fn(DVec2) -> DVec2,
    strip: &Strip,
    z: &dyn Fn(DVec2, f64) -> f64,
) {
    let at = |a: f64, v: f64| place(DVec2::new(a, v)).as_vec2();
    let quads: Vec<[Vec2; 4]> = strip
        .cuts
        .windows(2)
        .filter(|w| w[1][0] - w[0][0] > 0.01)
        .map(|w| {
            let ([a, lo, hi], [b, lo1, hi1]) = (w[0], w[1]);
            [at(a, lo), at(b, lo1), at(b, hi1), at(a, hi)]
        })
        .collect();
    let near = around(sheet, &quads);
    let old = |q: DVec2| height(sheet, &near, at(q.x, q.y));
    let new = |q: DVec2| z(q, old(q).into()) as f32;

    let (gone, mut shapes) = carve(sheet, &near, &quads);
    let rows = strip.rows;
    let grid: Vec<Vec<(DVec2, f32)>> = strip
        .cuts
        .iter()
        .map(|&[a, lo, hi]| {
            (0..=rows)
                .map(|k| DVec2::new(a, lo + (hi - lo) * k as f64 / rows as f64))
                .map(|q| (q, new(q)))
                .collect()
        })
        .collect();
    let corner = |(q, z): (DVec2, f32)| at(q.x, q.y).extend(z);
    let mut faces: Vec<[Vec3; 4]> = Vec::new();
    // Upright face along an edge with the strip to the left.
    let mut face = |p: (DVec2, f32), q: (DVec2, f32), out: DVec2| {
        let below = |c: (DVec2, f32)| corner((c.0, old(c.0 + out * 0.03)));
        let (a, b, c, d) = (corner(p), corner(q), below(p), below(q));
        if (a.z - c.z).max(b.z - d.z) > 0.01 {
            faces.push([c, d, b, a]);
        } else if (a.z - c.z).min(b.z - d.z) < -0.01 {
            faces.push([b, a, c, d]);
        }
    };
    // Corners between `p` and `q`, close enough to follow uneven ground.
    let follow = |p: (DVec2, f32), q: (DVec2, f32)| {
        let n = (p.0.distance(q.0) / 0.2).ceil() as usize;
        (1..n).map(move |i| p.0.lerp(q.0, i as f64 / n as f64))
    };
    for (i, w) in grid.windows(2).enumerate() {
        for k in 0..rows {
            let [a, b, c, d] = [w[0][k], w[1][k], w[1][k + 1], w[0][k + 1]];
            let mut q = [b, c, d].map(corner).to_vec();
            if i == 0 && !strip.ends {
                q.extend(follow(d, a).map(|q| corner((q, new(q)))));
            }
            q.push(corner(a));
            if i + 2 == grid.len() && !strip.ends {
                // Turned so that the first corner is off the last cut.
                q = vec![corner(d), corner(a), corner(b)];
                q.extend(follow(b, c).map(|q| corner((q, new(q)))));
                q.push(corner(c));
            }
            shapes.push((q, strip.ground, None));
        }
        if strip.faces[0] {
            face(w[0][0], w[1][0], DVec2::NEG_Y);
        }
        if strip.faces[1] {
            face(w[1][rows], w[0][rows], DVec2::Y);
        }
    }
    let (first, last) = (&grid[0], &grid[grid.len() - 1]);
    for k in (0..rows).filter(|_| strip.ends) {
        face(first[k + 1], first[k], DVec2::NEG_X);
        face(last[k], last[k + 1], DVec2::X);
    }

    replace(sheet, &gone, shapes, faces);
}

fn bounds(p: &[Vec2]) -> (Vec2, Vec2) {
    p.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |b, q| {
        (b.0.min(*q), b.1.max(*q))
    })
}

fn corners(sheet: &Sheet, t: &Triangle) -> [Vec3; 3] {
    t.v.map(|i| sheet.positions[i as usize])
}

/// Triangles which may lie within a meter of the shapes.
fn around(sheet: &Sheet, quads: &[[Vec2; 4]]) -> Vec<usize> {
    let (lo, hi) = bounds(&quads.concat());
    (0..sheet.triangles.len())
        .filter(|&i| {
            let (a, b) = bounds(&corners(sheet, &sheet.triangles[i]).map(Vec3::truncate));
            a.cmplt(hi + 1.0).all() && b.cmpgt(lo - 1.0).all()
        })
        .collect()
}

/// Marks the triangles which meet the convex `quads`, counterclockwise, and
/// returns what is left of those outside.
fn carve(sheet: &Sheet, near: &[usize], quads: &[[Vec2; 4]]) -> (Vec<bool>, Vec<Shape>) {
    let boxes: Vec<_> = quads.iter().map(|q| bounds(q)).collect();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut gone = vec![false; sheet.triangles.len()];
    for &i in near {
        let t = &sheet.triangles[i];
        let shape = corners(sheet, t).to_vec();
        let mut pieces = vec![shape];
        let mut cut = false;
        for (q, b) in quads.iter().zip(&boxes) {
            let mut kept = Vec::new();
            for mut inside in pieces {
                let flat: Vec<Vec2> = inside.iter().map(|p| p.truncate()).collect();
                let (lo, hi) = bounds(&flat);
                if lo.cmpge(b.1).any() || hi.cmple(b.0).any() {
                    kept.push(inside);
                    continue;
                }
                let whole = inside.clone();
                let mut outside = Vec::new();
                for k in 0..4 {
                    let (a, b) = (q[k], q[(k + 1) % 4]);
                    if a.distance_squared(b) < 1e-6 {
                        continue;
                    }
                    let [l, r] = split(&inside, a, b);
                    outside.push(r);
                    inside = l;
                    if inside.is_empty() {
                        break;
                    }
                }
                if inside.is_empty() {
                    kept.push(whole);
                } else {
                    cut = true;
                    kept.extend(outside.into_iter().filter(|p| !p.is_empty()));
                }
            }
            pieces = kept;
        }
        if cut {
            gone[i] = true;
            shapes.extend(pieces.into_iter().map(|p| (p, t.ground, t.edge)));
        }
    }
    (gone, shapes)
}

/// Drops the triangles which are `gone`, and adds others.  Faces stand upright.
fn replace(sheet: &mut Sheet, gone: &[bool], shapes: Vec<Shape>, faces: Vec<[Vec3; 4]>) {
    let mut i = 0;
    sheet.triangles.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
    let mut known = Corners {
        positions: &mut sheet.positions,
        known: HashMap::new(),
    };
    for (shape, ground, edge) in shapes {
        let v: Vec<u32> = shape.iter().map(|&p| known.at(p)).collect();
        for k in 2..v.len() {
            let v = [v[0], v[k - 1], v[k]];
            if v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
                sheet.triangles.push(Triangle { v, ground, edge });
            }
        }
    }
    known.known.clear();
    for f in faces {
        let v = f.map(|p| known.at(p));
        for v in [[v[0], v[1], v[2]], [v[0], v[2], v[3]]] {
            if v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
                sheet.triangles.push(Triangle {
                    v,
                    ground: Ground::CurbFace,
                    edge: None,
                });
            }
        }
    }
}

/// Convex pieces which cover a ring, counterclockwise.  A side may have no length.
fn pieces(ring: &[Vec2]) -> Vec<[Vec2; 4]> {
    let mut cuts: Vec<f32> = ring.iter().map(|p| p.x).collect();
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let sides = || ring.iter().zip(ring.iter().cycle().skip(1));
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        let [x0, x1] = [w[0], w[1]];
        let middle = (x0 + x1) / 2.0;
        let mut lines: Vec<[f32; 2]> = sides()
            .filter(|(a, b)| (a.x > middle) != (b.x > middle))
            .map(|(a, b)| [x0, x1].map(|x| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x)))
            .collect();
        lines.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        out.extend(lines.as_chunks::<2>().0.iter().map(|l| {
            [
                Vec2::new(x0, l[0][0]),
                Vec2::new(x1, l[0][1]),
                Vec2::new(x1, l[1][1]),
                Vec2::new(x0, l[1][0]),
            ]
        }));
    }
    out
}

/// Puts a level floor in place of the ground within a ring, counterclockwise,
/// with upright faces to the ground around, except at the end of the tile.
pub(super) fn level(sheet: &mut Sheet, ring: &[Vec2], z: f32, ground: Ground) {
    /// Meters between places where a face follows the ground.
    const STEP: f32 = 1.0;
    let quads = pieces(ring);
    let near = around(sheet, &quads);
    let (gone, mut shapes) = carve(sheet, &near, &quads);
    shapes.extend(
        quads
            .iter()
            .map(|q| (q.map(|p| p.extend(z)).to_vec(), ground, None)),
    );
    let mut faces = Vec::new();
    let end = |x: f32| x < 0.01 || x > TILE_SIZE as f32 - 0.01;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if end(a.x) && a.x == b.x || end(a.y) && a.y == b.y {
            continue;
        }
        let out = -(b - a).normalize_or_zero().perp() * 0.03;
        let n = (a.distance(b) / STEP).ceil().max(1.0) as usize;
        let foot = |i: usize| {
            let p = a.lerp(b, i as f32 / n as f32);
            p.extend(height(sheet, &near, p + out))
        };
        for i in 0..n {
            let (p, q) = (foot(i), foot(i + 1));
            let (c, d) = (p.with_z(z), q.with_z(z));
            if (z - p.z).max(z - q.z) > 0.01 {
                faces.push([p, q, d, c]);
            } else if (z - p.z).min(z - q.z) < -0.01 {
                faces.push([d, c, p, q]);
            }
        }
    }
    replace(sheet, &gone, shapes, faces);
}

#[cfg(test)]
mod tests {
    use super::super::Level;
    use super::*;

    #[test]
    fn a_level_floor_replaces_the_ground_within_a_bent_ring() {
        let at = |x: f32, y: f32| Vec3::new(x, y, 0.1 * x);
        let ground = Ground::Land(None);
        let triangle = |v| Triangle {
            v,
            ground,
            edge: None,
        };
        let mut sheet = Sheet {
            positions: vec![at(0.0, 0.0), at(40.0, 0.0), at(40.0, 40.0), at(0.0, 40.0)],
            triangles: vec![triangle([0, 1, 2]), triangle([0, 2, 3])],
            level: Level::Base,
            part: 0,
        };
        let ring = [
            [10.0, 10.0],
            [30.0, 10.0],
            [30.0, 30.0],
            [20.0, 30.0],
            [20.0, 20.0],
            [10.0, 20.0],
        ]
        .map(Vec2::from);
        let floor = Ground::Road(rtd_core::world::Surface::Concrete);
        level(&mut sheet, &ring, 5.0, floor);
        let area = |keep: &dyn Fn(Ground) -> bool| -> f32 {
            let flat = sheet.triangles.iter().filter(|t| keep(t.ground)).map(|t| {
                let [a, b, c] = corners(&sheet, t).map(Vec3::truncate);
                (b - a).perp_dot(c - a) / 2.0
            });
            flat.sum()
        };
        assert!((area(&|g| g == floor) - 300.0).abs() < 0.1);
        assert!((area(&|g| g == ground) - 1300.0).abs() < 0.1);
    }
}
