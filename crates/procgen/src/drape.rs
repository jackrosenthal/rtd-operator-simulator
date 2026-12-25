//! Lays flat shapes on the finished ground, clipped to the ground's own
//! triangles, so that paint neither floats nor sinks.

use std::cell::RefCell;

use glam::{Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::{Ground, Sheet};

const CELLS: usize = 128;
const CELL: f32 = TILE_SIZE as f32 / CELLS as f32;

/// Triangles of one sheet by cell.
pub struct Drape<'a> {
    sheet: &'a Sheet,
    start: Vec<u32>,
    items: Vec<u32>,
    /// Last polygon that visited each triangle.
    seen: RefCell<(u32, Vec<u32>)>,
}

fn cell(v: f32) -> usize {
    ((v / CELL).max(0.0) as usize).min(CELLS - 1)
}

/// Vertex of a draped polygon.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub p: Vec2,
    pub uv: Vec2,
    pub color: [f32; 4],
}

impl Corner {
    pub fn new(p: Vec2, uv: Vec2, color: [f32; 4]) -> Self {
        Self { p, uv, color }
    }

    fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            p: self.p.lerp(o.p, t),
            uv: self.uv.lerp(o.uv, t),
            color: std::array::from_fn(|i| self.color[i] + (o.color[i] - self.color[i]) * t),
        }
    }
}

impl<'a> Drape<'a> {
    pub fn new(sheet: &'a Sheet) -> Self {
        let span = |v: [u32; 3]| {
            let p = v.map(|i| sheet.positions[i as usize].truncate());
            let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            (cell(lo.y)..=cell(hi.y))
                .flat_map(move |y| (cell(lo.x)..=cell(hi.x)).map(move |x| y * CELLS + x))
        };
        let mut start = vec![0u32; CELLS * CELLS + 1];
        for t in &sheet.triangles {
            span(t.v).for_each(|c| start[c + 1] += 1);
        }
        for c in 0..CELLS * CELLS {
            start[c + 1] += start[c];
        }
        let mut next = start.clone();
        let mut items = vec![0; start[CELLS * CELLS] as usize];
        for (i, t) in sheet.triangles.iter().enumerate() {
            for c in span(t.v) {
                items[next[c] as usize] = i as u32;
                next[c] += 1;
            }
        }
        Self {
            sheet,
            start,
            items,
            seen: RefCell::new((0, vec![0; sheet.triangles.len()])),
        }
    }

    /// Height and kind of the sheet at `p`.
    pub fn ground(&self, p: Vec2) -> Option<(f32, Ground)> {
        self.triangle(p).map(|(z, t)| (z, t.ground))
    }

    /// Height of the sheet at `p`, and the triangle there.
    pub fn triangle(&self, p: Vec2) -> Option<(f32, &'a rtd_world::surface::Triangle)> {
        let c = cell(p.y) * CELLS + cell(p.x);
        self.items[self.start[c] as usize..self.start[c + 1] as usize]
            .iter()
            .find_map(|&i| {
                let t = &self.sheet.triangles[i as usize];
                let [a, b, c] = t.v.map(|i| self.sheet.positions[i as usize]);
                let (e1, e2, q) = ((b - a).truncate(), (c - a).truncate(), p - a.truncate());
                let det = e1.perp_dot(e2);
                let (u, v) = (q.perp_dot(e2) / det, e1.perp_dot(q) / det);
                (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001)
                    .then_some((a.z + (b.z - a.z) * u + (c.z - a.z) * v, t))
            })
    }

    /// Adds a convex, counterclockwise polygon, `lift` meters above the
    /// ground, over the triangles that `on` accepts.
    pub fn polygon(
        &self,
        out: &mut MeshData,
        material: MaterialId,
        poly: &[Corner],
        lift: f32,
        on: impl Fn(&rtd_world::surface::Triangle) -> bool,
    ) {
        let lo = poly.iter().fold(Vec2::INFINITY, |a, c| a.min(c.p));
        let hi = poly.iter().fold(Vec2::NEG_INFINITY, |a, c| a.max(c.p));
        let size = TILE_SIZE as f32;
        if hi.cmple(Vec2::ZERO).any() || lo.cmpge(Vec2::splat(size)).any() {
            return;
        }
        let mut seen = self.seen.borrow_mut();
        seen.0 += 1;
        let stamp = seen.0;
        let (mut shape, mut next) = (Vec::with_capacity(12), Vec::with_capacity(12));
        for y in cell(lo.y)..=cell(hi.y) {
            for x in cell(lo.x)..=cell(hi.x) {
                let c = y * CELLS + x;
                for &i in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
                    if seen.1[i as usize] == stamp {
                        continue;
                    }
                    seen.1[i as usize] = stamp;
                    let tri = &self.sheet.triangles[i as usize];
                    if !on(tri) {
                        continue;
                    }
                    let v = tri.v.map(|i| self.sheet.positions[i as usize]);
                    let [a, b, c] = v.map(Vec3::truncate);
                    let apart = a.max(b).max(c).cmplt(lo) | a.min(b).min(c).cmpgt(hi);
                    if apart.any() {
                        continue;
                    }
                    shape.clear();
                    shape.extend_from_slice(poly);
                    for k in 0..3 {
                        let (a, b) = (v[k].truncate(), v[(k + 1) % 3].truncate());
                        clip(&shape, &mut next, a, b - a);
                        std::mem::swap(&mut shape, &mut next);
                        if shape.len() < 3 {
                            break;
                        }
                    }
                    if shape.len() < 3 {
                        continue;
                    }
                    let n = (v[1] - v[0]).cross(v[2] - v[0]);
                    let n = n.normalize_or(Vec3::Z);
                    if n.z < 0.3 {
                        continue;
                    }
                    let mut first = 0;
                    for (k, c) in shape.iter().enumerate() {
                        let d = c.p - v[0].truncate();
                        let z = v[0].z - (n.x * d.x + n.y * d.y) / n.z;
                        let ix = out.vertex(c.p.extend(z + lift), n, c.uv);
                        out.colors[ix as usize] =
                            c.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                        if k == 0 {
                            first = ix;
                        }
                    }
                    let idx: Vec<u32> = (2..shape.len() as u32)
                        .flat_map(|k| [first, first + k - 1, first + k])
                        .collect();
                    out.triangles(material, &idx);
                }
            }
        }
    }
}

/// Keeps the part of `shape` to the left of the line through `a` along `d`.
fn clip(shape: &[Corner], out: &mut Vec<Corner>, a: Vec2, d: Vec2) {
    out.clear();
    let side = |c: &Corner| d.perp_dot(c.p - a);
    for (i, c) in shape.iter().enumerate() {
        let n = &shape[(i + 1) % shape.len()];
        let (s, t) = (side(c), side(n));
        if s >= 0.0 {
            out.push(*c);
        }
        if (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0) {
            out.push(c.lerp(*n, s / (s - t)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtd_world::surface::{Level, Triangle};

    #[test]
    fn paint_follows_a_ridge() {
        let sheet = Sheet {
            positions: vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::new(10.0, 10.0, 1.0),
                Vec3::new(0.0, 10.0, 1.0),
                Vec3::new(10.0, 20.0, 0.0),
                Vec3::new(0.0, 20.0, 0.0),
            ],
            triangles: [[0, 1, 2], [0, 2, 3], [3, 2, 4], [3, 4, 5]]
                .map(|v| Triangle {
                    v,
                    ground: Ground::Gutter,
                    edge: None,
                })
                .to_vec(),
            level: Level::Base,
            part: 0,
        };
        let drape = Drape::new(&sheet);
        let mut out = MeshData::new();
        let c = |x, y| Corner::new(Vec2::new(x, y), Vec2::ZERO, [1.0; 4]);
        let quad = [c(4.0, 5.0), c(6.0, 5.0), c(6.0, 15.0), c(4.0, 15.0)];
        drape.polygon(&mut out, MaterialId(0), &quad, 0.0, |_| true);
        let area: f32 = out
            .indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| out.positions[i as usize].truncate());
                (b - a).perp_dot(c - a) / 2.0
            })
            .sum();
        assert!((area - 20.0).abs() < 1e-3);
        for p in &out.positions {
            assert!((p.z - (1.0 - (p.y - 10.0).abs() / 10.0)).abs() < 1e-4);
        }
    }
}
