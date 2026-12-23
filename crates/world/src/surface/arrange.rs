//! Cuts segments at their crossings on an integer grid, so that what remains
//! only meets at end points.

use std::collections::HashMap;

use glam::{DVec2, IVec2};

/// Grid units per meter.
const SCALE: f64 = 512.0;
/// Cells per side, over the tile.
const CELLS: i32 = 256;
const CELL: i32 = 1024;
/// A point this many units from a segment lies on the segment.
const TOUCH: f64 = 1.5;

#[derive(Default)]
pub struct Arrangement {
    pub points: Vec<IVec2>,
    index: HashMap<IVec2, u32, Hash>,
    pub segments: Vec<[u32; 2]>,
}

/// Multiplicative hash; keys are not adversarial.
#[derive(Clone, Copy, Default)]
struct Hash;
#[derive(Default)]
struct Hasher(u64);

impl std::hash::BuildHasher for Hash {
    type Hasher = Hasher;
    fn build_hasher(&self) -> Hasher {
        Hasher(0)
    }
}

impl std::hash::Hasher for Hasher {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u32(*b as u32);
        }
    }
    fn write_i32(&mut self, v: i32) {
        self.write_u32(v as u32);
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(23) ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

fn cell(v: i32) -> i32 {
    (v / CELL).clamp(0, CELLS - 1)
}

fn cells(a: IVec2, b: IVec2) -> impl Iterator<Item = usize> {
    let (lo, hi) = (a.min(b) - 2, a.max(b) + 2);
    let d = (b - a).as_dvec2();
    let slack = (d.x.abs() + d.y.abs()) * (CELL as f64 / 2.0 + 4.0);
    (cell(lo.y)..=cell(hi.y)).flat_map(move |y| {
        (cell(lo.x)..=cell(hi.x)).filter_map(move |x| {
            let c = DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL as f64;
            ((c - a.as_dvec2()).perp_dot(d).abs() <= slack).then_some((y * CELLS + x) as usize)
        })
    })
}

impl Arrangement {
    pub fn add(&mut self, p: DVec2) -> u32 {
        self.add_grid((p * SCALE).round().as_ivec2())
    }

    fn add_grid(&mut self, q: IVec2) -> u32 {
        *self.index.entry(q).or_insert_with(|| {
            self.points.push(q);
            self.points.len() as u32 - 1
        })
    }

    pub fn point(&self, i: u32) -> DVec2 {
        self.points[i as usize].as_dvec2() / SCALE
    }

    /// Splits every segment at crossings and at points that touch the
    /// segment, and drops duplicates.
    pub fn resolve(&mut self) {
        let mut point_cells = Lists::new();
        let mut segment_cells = Lists::new();
        let mut alive: Vec<bool> = Vec::new();
        let mut placed = 0;
        let mut fresh = std::mem::take(&mut self.segments);
        let mut cuts: Vec<(u32, u32)> = Vec::new();
        for _ in 0..12 {
            let first = self.segments.len();
            for s in fresh.drain(..).filter(|s| s[0] != s[1]) {
                let i = self.segments.len() as u32;
                self.segments.push(s);
                alive.push(true);
                let [p, q] = s.map(|i| self.points[i as usize]);
                cells(p, q).for_each(|c| segment_cells.push(c, i));
            }
            let points = placed;
            for (i, p) in self.points.iter().enumerate().skip(points) {
                let c = cell(p.y) * CELLS + cell(p.x);
                point_cells.push(c as usize, i as u32);
            }
            placed = self.points.len();

            cuts.clear();
            let touches = |s: u32, v: u32, this: &Self| {
                let [a, b] = this.segments[s as usize];
                if v == a || v == b {
                    return false;
                }
                let [pa, pb, p] = [a, b, v].map(|i| this.points[i as usize]);
                let (lo, hi) = (pa.min(pb) - 2, pa.max(pb) + 2);
                if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                    return false;
                }
                let (d, e) = ((pb - pa).as_dvec2(), (p - pa).as_dvec2());
                let (t, len2) = (e.dot(d), d.length_squared());
                t > 0.0 && t < len2 && e.perp_dot(d).powi(2) < TOUCH * TOUCH * len2
            };
            // New segments against all points, and new points against old
            // segments.
            for s in first..self.segments.len() {
                let [a, b] = self.segments[s].map(|i| self.points[i as usize]);
                for c in cells(a, b) {
                    for v in point_cells.iter(c) {
                        if touches(s as u32, v, self) {
                            cuts.push((s as u32, v));
                        }
                    }
                }
            }
            for v in points..self.points.len() {
                let p = self.points[v];
                for s in segment_cells.iter((cell(p.y) * CELLS + cell(p.x)) as usize) {
                    if (s as usize) < first && alive[s as usize] && touches(s, v as u32, self) {
                        cuts.push((s, v as u32));
                    }
                }
            }
            for s in first..self.segments.len() {
                let [a, b] = self.segments[s];
                let (pa, pb) = (self.points[a as usize], self.points[b as usize]);
                for c in cells(pa, pb) {
                    for o in segment_cells.iter(c) {
                        if o as usize >= s && o as usize >= first || !alive[o as usize] {
                            continue;
                        }
                        let [i, j] = self.segments[o as usize];
                        if i == a || i == b || j == a || j == b {
                            continue;
                        }
                        let (qi, qj) = (self.points[i as usize], self.points[j as usize]);
                        if let Some(x) = crossing(pa, pb, qi, qj) {
                            let v = self.add_grid(x);
                            for (s, [a, b]) in [(s as u32, [a, b]), (o, [i, j])] {
                                if v != a && v != b {
                                    cuts.push((s, v));
                                }
                            }
                        }
                    }
                }
            }
            if cuts.is_empty() {
                break;
            }
            cuts.sort_unstable();
            cuts.dedup();
            for group in cuts.chunk_by_mut(|a, b| a.0 == b.0) {
                let s = group[0].0 as usize;
                alive[s] = false;
                let [a, b] = self.segments[s];
                let (pa, pb) = (self.points[a as usize], self.points[b as usize]);
                let d = (pb - pa).as_i64vec2();
                group.sort_by_key(|(_, v)| (self.points[*v as usize] - pa).as_i64vec2().dot(d));
                let mut prev = a;
                for v in group.iter().map(|c| c.1).chain([b]) {
                    fresh.push([prev, v]);
                    prev = v;
                }
            }
        }
        let mut keep = alive.into_iter();
        self.segments.retain(|_| keep.next().unwrap());
        for s in &mut self.segments {
            s.sort();
        }
        self.segments.sort_unstable();
        self.segments.dedup();
    }
}

/// Linked lists of numbers, one per cell.
struct Lists {
    head: Vec<u32>,
    items: Vec<(u32, u32)>,
}

impl Lists {
    fn new() -> Self {
        Self {
            head: vec![u32::MAX; (CELLS * CELLS) as usize],
            items: Vec::new(),
        }
    }

    fn push(&mut self, cell: usize, item: u32) {
        self.items.push((item, self.head[cell]));
        self.head[cell] = self.items.len() as u32 - 1;
    }

    fn iter(&self, cell: usize) -> impl Iterator<Item = u32> {
        let mut at = self.head[cell];
        std::iter::from_fn(move || {
            let &(item, next) = self.items.get(at as usize)?;
            at = next;
            Some(item)
        })
    }
}

/// Rounded point where two segments cross inside both.
fn crossing(a: IVec2, b: IVec2, c: IVec2, d: IVec2) -> Option<IVec2> {
    if a.max(b).cmplt(c.min(d)).any() || c.max(d).cmplt(a.min(b)).any() {
        return None;
    }
    let [a, b, c, d] = [a, b, c, d].map(|p| p.as_i64vec2());
    let cross = |u: glam::I64Vec2, v: glam::I64Vec2| u.x * v.y - u.y * v.x;
    let (r, s) = (b - a, d - c);
    let (o1, o2) = (cross(r, c - a), cross(r, d - a));
    let (o3, o4) = (cross(s, a - c), cross(s, b - c));
    if (o1 > 0) == (o2 > 0) || (o3 > 0) == (o4 > 0) || o1 == 0 || o2 == 0 || o3 == 0 || o4 == 0 {
        return None;
    }
    let t = o3 as f64 / (o3 - o4) as f64;
    Some((a.as_dvec2() + r.as_dvec2() * t).round().as_ivec2())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No two segments of the result cross, and no point lies inside one.
    fn check(a: &Arrangement) {
        for (i, &[p, q]) in a.segments.iter().enumerate() {
            let (p, q) = (a.points[p as usize], a.points[q as usize]);
            for &[r, s] in &a.segments[..i] {
                let (r, s) = (a.points[r as usize], a.points[s as usize]);
                assert_eq!(crossing(p, q, r, s), None);
            }
            let d = (q - p).as_dvec2();
            for v in &a.points {
                let e = (*v - p).as_dvec2();
                let t = e.dot(d);
                let on = t > 0.0 && t < d.length_squared() && e.perp_dot(d) == 0.0;
                assert!(!on);
            }
        }
    }

    #[test]
    fn dense_crossings_resolve() {
        let mut a = Arrangement::default();
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f64 / (1u64 << 24) as f64 * 40.0 + 100.0
        };
        for _ in 0..60 {
            let p = a.add(DVec2::new(next(), next()));
            let q = a.add(DVec2::new(next(), next()));
            a.segments.push([p, q]);
        }
        a.resolve();
        assert!(a.segments.len() > 300);
        check(&a);
    }

    #[test]
    fn overlapping_lines_merge() {
        let mut a = Arrangement::default();
        let p: Vec<u32> = [0.0, 10.0, 4.0, 20.0]
            .map(|x| a.add(DVec2::new(x, 5.0)))
            .to_vec();
        a.segments = vec![[p[0], p[1]], [p[2], p[3]]];
        a.resolve();
        assert_eq!(a.segments.len(), 3);
    }
}
