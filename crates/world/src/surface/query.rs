use glam::{Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::EdgeIx;

use super::{Ground, Level, Sheet};

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub z: f64,
    pub normal: Vec3,
    pub ground: Ground,
    pub level: Level,
    pub edge: Option<EdgeIx>,
}

const CELLS: usize = 128;
const CELL: f32 = TILE_SIZE as f32 / CELLS as f32;

/// Triangles by 4 m cell, in one flat list.
#[derive(Clone, Debug, Default)]
pub(super) struct Grid {
    start: Vec<u32>,
    /// `(sheet, triangle)`.
    items: Vec<(u32, u32)>,
}

fn cell(v: f32) -> usize {
    ((v / CELL).max(0.0) as usize).min(CELLS - 1)
}

impl Grid {
    pub fn new(sheets: &[Sheet]) -> Self {
        let mut found: Vec<(u32, u32, u32)> = Vec::new();
        for (si, s) in sheets.iter().enumerate() {
            for (ti, t) in s.triangles.iter().enumerate() {
                let p = t.v.map(|i| s.positions[i as usize].truncate());
                let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                let (x0, x1, y0, y1) = (cell(lo.x), cell(hi.x), cell(lo.y), cell(hi.y));
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let min = Vec2::new(x as f32, y as f32) * CELL;
                        // A single row or column of cells needs no closer look.
                        if x0 == x1 || y0 == y1 || overlaps(p, min, min + CELL) {
                            found.push(((y * CELLS + x) as u32, si as u32, ti as u32));
                        }
                    }
                }
            }
        }
        let mut start = vec![0u32; CELLS * CELLS + 1];
        for f in &found {
            start[f.0 as usize + 1] += 1;
        }
        for c in 0..CELLS * CELLS {
            start[c + 1] += start[c];
        }
        let mut next = start.clone();
        let mut items = vec![(0, 0); found.len()];
        for (c, s, t) in found {
            items[next[c as usize] as usize] = (s, t);
            next[c as usize] += 1;
        }
        Self { start, items }
    }

    pub fn at(&self, sheets: &[Sheet], p: Vec2, near: f32, reach: f32) -> Option<Hit> {
        let c = cell(p.y) * CELLS + cell(p.x);
        let mut best: Option<(f32, Hit)> = None;
        for &(s, t) in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
            let sheet = &sheets[s as usize];
            let t = &sheet.triangles[t as usize];
            let [a, b, c] = t.v.map(|i| sheet.positions[i as usize]);
            let (e1, e2, q) = ((b - a).truncate(), (c - a).truncate(), p - a.truncate());
            let det = e1.perp_dot(e2);
            if det <= 1e-9 {
                continue;
            }
            let (u, v) = (q.perp_dot(e2) / det, e1.perp_dot(q) / det);
            const EDGE: f32 = -1e-4;
            if u < EDGE || v < EDGE || u + v > 1.0 - EDGE {
                continue;
            }
            let z = a.z + (b.z - a.z) * u + (c.z - a.z) * v;
            let gap = (z - near).abs();
            if z.is_nan() || z > near + reach || best.as_ref().is_some_and(|(g, _)| *g <= gap) {
                continue;
            }
            best = Some((
                gap,
                Hit {
                    z: z as f64,
                    normal: (b - a).cross(c - a).normalize_or(Vec3::Z),
                    ground: t.ground,
                    level: sheet.level,
                    edge: t.edge,
                },
            ));
        }
        best.map(|b| b.1)
    }
}

/// Separating axis test of a triangle and a box; the box's axes are already
/// known to overlap.
fn overlaps(p: [Vec2; 3], min: Vec2, max: Vec2) -> bool {
    (0..3).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % 3]);
        let n = (b - a).perp();
        // Farthest box corner toward the inside.
        let far = Vec2::new(
            if n.x > 0.0 { max.x } else { min.x },
            if n.y > 0.0 { max.y } else { min.y },
        );
        n.dot(far - a) >= -1e-3
    })
}
