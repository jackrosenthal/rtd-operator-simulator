//! Which parts of the land in the distance a camera can see.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use glam::{DVec2, DVec3};
use rayon::prelude::*;

/// Radius of the earth, enlarged for the light that air bends.
pub const EARTH: f64 = 7_430_000.0;

/// Squares of the land, and whether any eye sees them.
pub struct Sight {
    corner: DVec2,
    cell: f64,
    width: usize,
    seen: Vec<bool>,
}

impl Sight {
    /// `heights` returns the lowest and the highest land of a square, by
    /// column and row.  Land counts as seen up to `slack` meters per meter of
    /// distance below the line of sight.
    pub fn new(
        corner: DVec2,
        cell: f64,
        [width, height]: [usize; 2],
        heights: impl Fn(usize, usize) -> [f32; 2] + Sync,
        eyes: &[DVec3],
        slack: f64,
    ) -> Self {
        const RAYS: usize = 8192;
        let marks: Vec<AtomicBool> = (0..width * height).map(|_| false.into()).collect();
        let ray = |k: usize| {
            let eye = eyes[k / RAYS];
            let turn = (k % RAYS) as f64 / RAYS as f64 * std::f64::consts::TAU;
            let along = DVec2::from_angle(turn);
            let from = (eye.truncate() - corner) / cell;
            let mut top = f64::MIN;
            // In squares.  The nearest land is always seen.
            let mut d = 0.0;
            loop {
                let q = from + along * d;
                let (i, j) = (q.x.floor(), q.y.floor());
                if i < 0.0 || j < 0.0 || i >= width as f64 || j >= height as f64 {
                    break;
                }
                let (i, j) = (i as usize, j as usize);
                let [low, high] = heights(i, j).map(f64::from);
                let far = d * cell;
                let base = eye.z + far * far / (2.0 * EARTH);
                // Land hides others from the end of the square where it hides
                // least, and shows at the end where it shows best.
                let slope = |rise: f64, better: bool| {
                    let near = (rise > 0.0) == better;
                    rise / if near { far - cell } else { far + cell }
                };
                if d < 2.0 {
                    marks[j * width + i].store(true, Relaxed);
                } else {
                    if slope(high - base, true) >= top - slack {
                        marks[j * width + i].store(true, Relaxed);
                    }
                    top = top.max(slope(low - base, false));
                }
                d += 0.8;
            }
        };
        (0..eyes.len() * RAYS).into_par_iter().for_each(ray);
        // Rays far out pass between squares.
        let mut seen = vec![false; width * height];
        let rows = seen.par_chunks_mut(width).enumerate();
        rows.for_each(|(j, row)| {
            for (i, s) in row.iter_mut().enumerate() {
                let xs = i.saturating_sub(1)..(i + 2).min(width);
                *s = (j.saturating_sub(1)..(j + 2).min(height))
                    .any(|y| xs.clone().any(|x| marks[y * width + x].load(Relaxed)));
            }
        });
        Self {
            corner,
            cell,
            width,
            seen,
        }
    }

    /// Whether land around a point may be seen.  Unknown land may be.
    pub fn sees(&self, p: DVec2) -> bool {
        let q = ((p - self.corner) / self.cell).floor();
        if q.min_element() < 0.0 || q.x >= self.width as f64 {
            return true;
        }
        let k = q.y as usize * self.width + q.x as usize;
        self.seen.get(k).copied().unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ridge_hides_the_valley_behind_but_not_the_peak() {
        let ridge = |i: usize| match i {
            60 => 100.0,
            90 => 400.0,
            _ => 0.0,
        };
        let sight = |up: f64| {
            let heights = |i: usize, _| [ridge(i); 2];
            let eye = DVec3::new(2000.0, 5000.0, up);
            Sight::new(DVec2::ZERO, 100.0, [120, 100], heights, &[eye], 0.001)
        };
        let at = |i: f64| DVec2::new(i * 100.0 + 50.0, 5000.0);
        let low = sight(2.0);
        assert!([40.0, 60.0, 90.0].iter().all(|&i| low.sees(at(i))));
        assert!([65.0, 80.0, 100.0].iter().all(|&i| !low.sees(at(i))));
        // From high up, the valley shows.
        assert!(sight(1500.0).sees(at(80.0)));
    }
}
