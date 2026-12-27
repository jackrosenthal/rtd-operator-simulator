//! Finds painted lane lines in photos of straightened streets.

use glam::DVec2;

use super::source::Photo;
use crate::geom;

/// Meters between samples across and along a street.
const ACROSS: f64 = 0.075;
const ALONG: f64 = 0.3;
/// Meters from one dash to the next.
const DASHES: f64 = 12.19;

/// A painted line which runs along a street.
#[derive(Clone, Copy, Debug)]
pub struct Stripe {
    /// Meters left of the line that was given.
    pub at: f64,
    /// Share of the street's length with paint: about 0.25 for a dashed line,
    /// and more for a solid one.
    pub duty: f64,
    pub yellow: bool,
    /// How much a yellow line, with any other line close beside, swells and
    /// fades with every dash: about 0 for solid lines, and 0.3 or more where one
    /// of two is dashed.
    pub beat: f64,
}

/// Paint seen across a street, added up along the street.
#[derive(Clone)]
pub struct Profile {
    /// Meters left of the middle where the profile starts and ends.
    right: f64,
    left: f64,
    white: Vec<f32>,
    yellow: Vec<f32>,
    /// Strength of yellow, and how much of the strength comes and goes.
    glow: Vec<f32>,
    wave: Vec<f32>,
    rows: f32,
}

impl Profile {
    pub fn new(right: f64, left: f64) -> Self {
        let n = ((left - right) / ACROSS) as usize + 1;
        Self {
            right,
            left,
            white: vec![0.0; n],
            yellow: vec![0.0; n],
            glow: vec![0.0; n],
            wave: vec![0.0; n],
            rows: 0.0,
        }
    }

    /// Adds the street from `from` to `to` meters along `line`, whose middle
    /// lies `drift` meters left of the line.  `shift` leads from our map to
    /// the photo.
    pub fn add(
        &mut self,
        photo: &Photo,
        shift: DVec2,
        line: &[DVec2],
        (from, to): (f64, f64),
        drift: impl Fn(f64) -> f64,
    ) {
        let cum = geom::cumulative(line);
        let n = self.white.len();
        let rows = ((to - from) / ALONG).max(1.0) as usize;
        let near = (0.3 / ACROSS) as usize;
        let far = (0.75 / ACROSS) as usize;
        // Strength, and the same turned with the dashes.
        let mut sums = vec![[0.0f32; 3]; n];
        for k in 0..rows {
            let s = from + (k as f64 + 0.5) * ALONG;
            let (p, d) = geom::point_at(line, &cum, s);
            let side = geom::left(d);
            let p = p + side * drift(s) + shift;
            // The projection is affine over a street's width.
            let a = photo.pixel(p + side * self.right);
            let step = (photo.pixel(p + side * self.left) - a) / (n - 1) as f64;
            let row: Option<Vec<[f32; 4]>> =
                (0..n).map(|i| photo.sample(a + step * i as f64)).collect();
            // Photos are black where nobody flew.
            let dark = |v: &[f32; 4]| v[0] + v[1] + v[2] < 6.0;
            let Some(row) = row.filter(|r| r.iter().filter(|v| dark(v)).count() * 4 < n) else {
                continue;
            };
            self.rows += 1.0;
            let bright: Vec<f32> = row.iter().map(|v| v[0].min(v[1]).min(v[2])).collect();
            let warm: Vec<f32> = row.iter().map(|v| (v[0] + v[1]) / 2.0 - v[2]).collect();
            let stands_out = |v: &[f32], i: usize, by: f32| {
                let mean = |r: std::ops::Range<usize>| {
                    let m = r.len() as f32;
                    v[r].iter().sum::<f32>() / m
                };
                v[i] - mean(i - far..i - near) > by && v[i] - mean(i + near + 1..i + far + 1) > by
            };
            let (sin, cos) = (std::f64::consts::TAU * s / DASHES).sin_cos();
            for i in far..n - far {
                let mean = |r: std::ops::Range<usize>| {
                    let m = r.len() as f32;
                    warm[r].iter().sum::<f32>() / m
                };
                let sides = mean(i - far..i - near).max(mean(i + near + 1..i + far + 1));
                let by = (warm[i] - sides).max(0.0);
                for (sum, turn) in sums[i].iter_mut().zip([1.0, cos as f32, sin as f32]) {
                    *sum += by * turn;
                }
                if stands_out(&warm, i, 14.0) {
                    self.yellow[i] += 1.0;
                } else if stands_out(&bright, i, 16.0) {
                    self.white[i] += 1.0;
                }
            }
        }
        let band = (0.3 / ACROSS) as usize;
        for i in band..n - band {
            let mut all = [0.0f32; 3];
            for sum in &sums[i - band..=i + band] {
                all.iter_mut().zip(sum).for_each(|(a, b)| *a += b);
            }
            self.glow[i] += all[0];
            self.wave[i] += 2.0 * all[1].hypot(all[2]);
        }
    }

    /// Adds what another profile of the same size saw.
    pub fn join(&mut self, other: &Self) {
        for (a, b) in [
            (&mut self.white, &other.white),
            (&mut self.yellow, &other.yellow),
            (&mut self.glow, &other.glow),
            (&mut self.wave, &other.wave),
        ] {
            a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
        }
        self.rows += other.rows;
    }

    /// Meters of street which the photo shows.
    pub fn meters(&self) -> f64 {
        f64::from(self.rows) * ALONG
    }

    /// Lines from right to left.
    pub fn stripes(&self) -> Vec<Stripe> {
        let n = self.white.len();
        let wide = (0.45 / ACROSS) as usize;
        let mut out = Vec::new();
        for (v, yellow) in [(&self.white, false), (&self.yellow, true)] {
            // Paint wanders a little about the line, so add up its
            // neighborhood.
            let sum: Vec<f64> = (0..n)
                .map(|i| {
                    let part = &v[i.saturating_sub(2)..(i + 3).min(n)];
                    f64::from(part.iter().sum::<f32>() / 2.0 / self.rows.max(1.0))
                })
                .collect();
            for i in 0..n {
                let around = i.saturating_sub(wide)..(i + wide + 1).min(n);
                let top = |j: usize| sum[j] < sum[i] || sum[j] == sum[i] && j >= i;
                if sum[i] > 0.1 && around.clone().all(top) {
                    out.push(Stripe {
                        at: self.right + i as f64 * ACROSS,
                        duty: sum[i].min(1.0),
                        yellow,
                        beat: f64::from(self.wave[i] / self.glow[i].max(1.0)),
                    });
                }
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        out
    }
}
