//! Heights from a survey, finer than a tile's terrain, for rock and ledges
//! beside mountain roads.

use glam::DVec2;
use rtd_core::geo::TILE_SIZE;

/// Samples along each side of a tile, one per meter.
pub const SIDE: usize = TILE_SIZE as usize + 1;

/// Meters between the samples of a tile's terrain.
const POST: usize = 8;

/// Height of the land every meter, in rows from the southwest corner.
pub struct Relief(pub Vec<f32>);

impl Relief {
    fn get(&self, x: usize, y: usize) -> f64 {
        f64::from(self.0[y * SIDE + x])
    }

    /// Bilinear height at a position relative to the tile.
    pub fn at(&self, p: DVec2) -> f64 {
        let q = p.clamp(DVec2::ZERO, DVec2::splat(SIDE as f64 - 1.000_001));
        let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
        let low = self.get(x, y) + (self.get(x + 1, y) - self.get(x, y)) * f.x;
        let high = self.get(x, y + 1) + (self.get(x + 1, y + 1) - self.get(x, y + 1)) * f.x;
        low + (high - low) * f.y
    }

    /// Lowest height within `r` meters, for land which must not hide the finer
    /// land that it stands for.
    pub fn floor(&self, p: DVec2, r: i32) -> f64 {
        let c = p.round().as_ivec2();
        let mut low = self.at(p);
        for y in (-r..=r).step_by(r.max(1) as usize) {
            for x in (-r..=r).step_by(r.max(1) as usize) {
                let q = (c + glam::IVec2::new(x, y))
                    .clamp(glam::IVec2::ZERO, glam::IVec2::splat(SIDE as i32 - 1));
                low = low.min(self.get(q.x as usize, q.y as usize));
            }
        }
        low
    }

    /// Points between the posts of the terrain which a mesh needs to miss the
    /// survey by no more than `slack` meters, down to `finest` meters apart.
    /// Points on the border are left out, since the neighbor lacks them.
    pub fn points(&self, finest: usize, slack: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
        let mut out = Vec::new();
        let mut step = POST / 2;
        while step >= finest {
            let wide = 2 * step;
            for y in (step..SIDE - 1).step_by(step) {
                // Rows between those of the wider grid hold only new points.
                let old = y.is_multiple_of(wide);
                let first = if old { step } else { 0 };
                for x in (first..SIDE - 1).step_by(if old { wide } else { step }) {
                    if x == 0 {
                        continue;
                    }
                    let (a, b) = match (old, x.is_multiple_of(wide)) {
                        (true, _) => (self.get(x - step, y), self.get(x + step, y)),
                        (_, true) => (self.get(x, y - step), self.get(x, y + step)),
                        _ => (
                            (self.get(x - step, y - step) + self.get(x + step, y + step)) / 2.0,
                            (self.get(x - step, y + step) + self.get(x + step, y - step)) / 2.0,
                        ),
                    };
                    let p = DVec2::new(x as f64, y as f64);
                    if (self.get(x, y) - (a + b) / 2.0).abs() > slack(p) {
                        out.push(p);
                    }
                }
            }
            step /= 2;
        }
        out
    }
}

/// Meters to the closest of some lines, in cells of 8 m.
pub struct Nearness {
    cells: Vec<f32>,
}

const CELL: f64 = 8.0;
/// Meters of cells around the tile, and the longest distance.
pub const FAR: f64 = 256.0;
const WIDE: usize = ((TILE_SIZE + 2.0 * FAR) / CELL) as usize;

impl Nearness {
    pub fn new<'a>(lines: impl Iterator<Item = &'a [DVec2]>) -> Self {
        let mut cells = vec![FAR as f32; WIDE * WIDE];
        for w in lines.flat_map(|l| l.windows(2)) {
            let n = (w[0].distance(w[1]) / CELL * 2.0).ceil().max(1.0);
            for k in 0..=n as usize {
                let q = (w[0].lerp(w[1], k as f64 / n) + FAR) / CELL;
                if q.min_element() >= 0.0 && q.max_element() < WIDE as f64 {
                    cells[q.y as usize * WIDE + q.x as usize] = 0.0;
                }
            }
        }
        // Distances grow from cell to cell, forward and then backward.
        let near = [(1, 0, 8.0), (0, 1, 8.0), (1, 1, 11.3), (-1, 1, 11.3f32)];
        for back in [false, true] {
            for k in 0..WIDE * WIDE {
                let k = if back { WIDE * WIDE - 1 - k } else { k };
                let (x, y) = ((k % WIDE) as isize, (k / WIDE) as isize);
                for (i, j, d) in near {
                    let sign = if back { 1 } else { -1 };
                    let (i, j) = (x + sign * i, y + sign * j);
                    if (0..WIDE as isize).contains(&i) && (0..WIDE as isize).contains(&j) {
                        let from = cells[j as usize * WIDE + i as usize] + d;
                        cells[k] = cells[k].min(from);
                    }
                }
            }
        }
        Self { cells }
    }

    pub fn at(&self, p: DVec2) -> f64 {
        let q = ((p + FAR) / CELL).clamp(DVec2::ZERO, DVec2::splat(WIDE as f64 - 1.0));
        f64::from(self.cells[q.y as usize * WIDE + q.x as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_gather_where_the_land_is_rough() {
        // A plane, with a cliff of 10 m along x = 101.
        let z = |k: usize| (k % SIDE) as f32 * 0.5 + if k % SIDE > 100 { 10.0 } else { 0.0 };
        let r = Relief((0..SIDE * SIDE).map(z).collect());
        let points = r.points(1, |_| 0.3);
        assert!(points.iter().all(|p| (95.0..=105.0).contains(&p.x)));
        for y in 1..SIDE - 1 {
            assert!(points.contains(&DVec2::new(101.0, y as f64)), "{y}");
        }
    }

    #[test]
    fn distances_grow_from_the_lines() {
        let line = [DVec2::new(-20.0, 100.0), DVec2::new(600.0, 100.0)];
        let n = Nearness::new([&line[..]].into_iter());
        assert!(n.at(DVec2::new(256.0, 100.0)) < 8.0);
        let d = n.at(DVec2::new(256.0, 220.0));
        assert!((110.0..130.0).contains(&d), "{d}");
    }
}
