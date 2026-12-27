//! Finds painted turn arrows in photos of straightened streets.

use std::sync::LazyLock;

use glam::DVec2;
use rtd_core::world::{TURN_LEFT, TURN_RIGHT, TURN_THROUGH};

use super::source::Photo;
use crate::geom;

/// Meters between samples.
const CELL: f64 = 0.1;
/// Height and width of the template, in cells.
const TALL: usize = 34;
const WIDE: usize = 30;

/// A painted arrow which points along a lane, and then left or right.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    /// Meters along the line that was given.
    pub along: f64,
    /// Meters to the right of the middle, or from the left curb.
    pub at: f64,
    pub turns: u8,
    /// Whether the arrow points along the line, and not back.
    pub forward: bool,
    /// Certainty, from 0 to 1.
    pub weight: f64,
}

/// A left arrow as Colorado paints them, 2.4 m tall, seen from above: rows from
/// the far end, and columns from the left.
static LEFT: LazyLock<Vec<f32>> = LazyLock::new(|| {
    // The shaft from the bottom to the head, with half its width, in meters.
    const SHAFT: [([f64; 2], f64); 6] = [
        ([0.76, -1.2], 0.11),
        ([0.74, -0.5], 0.13),
        ([0.6, 0.02], 0.15),
        ([0.3, 0.33], 0.17),
        ([-0.05, 0.45], 0.19),
        ([-0.45, 0.45], 0.2),
    ];
    const HEAD: [[f64; 2]; 4] = [[-0.95, 0.4], [-0.1, 1.15], [-0.25, 0.45], [-0.3, -0.45]];
    let head = HEAD.map(DVec2::from);
    let inside = |p: DVec2| {
        let shaft = SHAFT.windows(2).any(|w| {
            let (a, b) = (DVec2::from(w[0].0), DVec2::from(w[1].0));
            let (d, t) = geom::seg_dist(p, a, b);
            d < w[0].1 + (w[1].1 - w[0].1) * t
        });
        let mut odd = false;
        for (i, a) in head.iter().enumerate() {
            let b = head[(i + 1) % head.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                odd = !odd;
            }
        }
        shaft || odd
    };
    // A photo's pixel blurs over about two cells.
    let fine = 8;
    let mut out = Vec::with_capacity(TALL * WIDE);
    for r in 0..TALL {
        for c in 0..WIDE {
            let mut n = 0;
            for k in 0..fine * fine {
                let sub = |k: usize| ((k as f64 + 0.5) / fine as f64 - 0.5) * 1.8 + 0.5;
                let x = (c as f64 + sub(k % fine)) * CELL - WIDE as f64 * CELL / 2.0;
                let y = TALL as f64 * CELL / 2.0 - (r as f64 + sub(k / fine)) * CELL;
                n += usize::from(inside(DVec2::new(x, y)));
            }
            out.push(n as f32 / (fine * fine) as f32);
        }
    }
    out
});

/// Cells of the template with paint, among all and among every other.
static PAINT: LazyLock<[Vec<(usize, usize)>; 2]> = LazyLock::new(|| {
    [1, 2].map(|skip| {
        let cells = (0..TALL)
            .step_by(skip)
            .flat_map(|r| (0..WIDE).step_by(skip).map(move |c| (r, c)));
        cells.filter(|(r, c)| LEFT[r * WIDE + c] > 0.6).collect()
    })
});

/// Brightness of a street against the ground around: rows along the street, and
/// columns from left to right.
struct Grid {
    v: Vec<f32>,
    rows: usize,
    cols: usize,
}

impl Grid {
    fn new(bright: Vec<f32>, rows: usize, cols: usize) -> Self {
        let mut sum = vec![0.0f64; (rows + 1) * (cols + 1)];
        for r in 0..rows {
            let mut line = 0.0;
            for c in 0..cols {
                line += f64::from(bright[r * cols + c]);
                sum[(r + 1) * (cols + 1) + c + 1] = sum[r * (cols + 1) + c + 1] + line;
            }
        }
        let reach = 15;
        let v = (0..rows * cols)
            .map(|i| {
                let (r, c) = (i / cols, i % cols);
                let (r0, r1) = (r.saturating_sub(reach), (r + reach + 1).min(rows));
                let (c0, c1) = (c.saturating_sub(reach), (c + reach + 1).min(cols));
                let at = |r: usize, c: usize| sum[r * (cols + 1) + c];
                let all = at(r1, c1) - at(r0, c1) - at(r1, c0) + at(r0, c0);
                let mean = (all / ((r1 - r0) * (c1 - c0)) as f64) as f32;
                ((bright[i] - mean) / mean.max(25.0)).clamp(-0.3, 0.6)
            })
            .collect();
        Self { v, rows, cols }
    }

    /// Value `ahead` rows and `right` columns from a place, as seen when facing
    /// along the street or back.
    fn at(&self, (r, c): (usize, usize), ahead: i32, right: i32, forward: bool) -> Option<f32> {
        let sign = if forward { 1 } else { -1 };
        let (r, c) = (r as i32 + sign * ahead, c as i32 + sign * right);
        let inside = (0..self.rows as i32).contains(&r) && (0..self.cols as i32).contains(&c);
        inside.then(|| self.v[r as usize * self.cols + c as usize])
    }

    /// Likeness to the template at a place, from every `skip`th cell.
    fn likeness(&self, at: (usize, usize), left: bool, forward: bool, skip: usize) -> f32 {
        let sign = if forward { 1 } else { -1 };
        // Cell under a row and a column of the left arrow.
        let cell = |r: usize, c: usize| {
            let c = if left { c } else { WIDE - 1 - c };
            let r = at.0 as i32 + sign * (TALL as i32 / 2 - r as i32);
            let c = at.1 as i32 + sign * (c as i32 - WIDE as i32 / 2);
            (r, c)
        };
        let inside = |(r, c): (i32, i32)| {
            (0..self.rows as i32).contains(&r) && (0..self.cols as i32).contains(&c)
        };
        if !inside(cell(0, 0)) || !inside(cell(TALL - 1, WIDE - 1)) {
            return 0.0;
        }
        let value = |r, c| {
            let (r, c) = cell(r, c);
            self.v[r as usize * self.cols + c as usize]
        };
        // Faint patterns in the asphalt are no paint, and most places are bare.
        let paint = &PAINT[skip - 1];
        let lit: f32 = paint.iter().map(|&(r, c)| value(r, c)).sum();
        if lit < 0.1 * paint.len() as f32 {
            return 0.0;
        }
        let (mut n, mut a, mut b, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for r in (0..TALL).step_by(skip) {
            for c in (0..WIDE).step_by(skip) {
                let (t, v) = (LEFT[r * WIDE + c], value(r, c));
                n += 1.0;
                a += v;
                b += t;
                aa += v * v;
                bb += t * t;
                ab += v * t;
            }
        }
        let spread = ((aa - a * a / n) * (bb - b * b / n)).sqrt();
        (ab - a * b / n) / spread.max(1e-6)
    }

    /// Whether the shaft runs on past the turn, to an arrow straight ahead.
    fn runs_on(&self, at: (usize, usize), left: bool, forward: bool) -> bool {
        let shaft: i32 = if left { 7 } else { -8 };
        let mut sum = 0.0;
        for ahead in 9..20 {
            let near = (shaft - 1..=shaft + 1).filter_map(|c| self.at(at, ahead, c, forward));
            sum += near.fold(0.0, f32::max);
        }
        sum / 11.0 > 0.15
    }
}

/// Arrows on the street from `from` to `to` meters along `line`, up to `half`
/// meters from the middle, which lies `drift` meters left of the line.  `shift`
/// leads from our map to the photo.  `least` is the likeness which counts, from
/// 0 to 1.
pub fn find(
    photo: &Photo,
    shift: DVec2,
    line: &[DVec2],
    (from, to): (f64, f64),
    half: f64,
    least: f32,
    drift: impl Fn(f64) -> f64,
) -> Vec<Arrow> {
    let cum = geom::cumulative(line);
    let (rows, cols) = (
        ((to - from) / CELL) as usize,
        (2.0 * half / CELL) as usize + 1,
    );
    if rows <= TALL || cols <= WIDE {
        return vec![];
    }
    let mut bright = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        let s = from + (r as f64 + 0.5) * CELL;
        let (p, d) = geom::point_at(line, &cum, s);
        let side = geom::left(d);
        let p = p + side * drift(s) + shift;
        let a = photo.pixel(p + side * half);
        let step = (photo.pixel(p - side * half) - a) / (cols - 1) as f64;
        for c in 0..cols {
            let v = photo.sample(a + step * c as f64);
            // Repeat the row before where no photo is stored.
            let before = r.checked_sub(1).map_or(100.0, |r| bright[r * cols + c]);
            bright.push(match v {
                Some(v) if v[0] + v[1] + v[2] >= 6.0 => v[0].min(v[1]).min(v[2]),
                _ => before,
            });
        }
    }
    let grid = Grid::new(bright, rows, cols);
    let mut found: Vec<(f32, usize, usize, bool, bool)> = Vec::new();
    for (left, forward) in [(true, true), (true, false), (false, true), (false, false)] {
        for r in (TALL / 2..rows - TALL / 2).step_by(2) {
            for c in (WIDE / 2..cols - WIDE / 2).step_by(2) {
                if grid.likeness((r, c), left, forward, 2) < least - 0.15 {
                    continue;
                }
                let around = (r - 1..=r + 1).flat_map(|r| (c - 1..=c + 1).map(move |c| (r, c)));
                let best = around
                    .map(|p| (grid.likeness(p, left, forward, 1), p.0, p.1, left, forward))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                found.extend(best.filter(|b| b.0 >= least));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(f32, usize, usize, bool, bool)> = Vec::new();
    for f in found {
        let apart =
            |k: &(f32, usize, usize, bool, bool)| k.1.abs_diff(f.1) > 30 || k.2.abs_diff(f.2) > 15;
        if kept.iter().all(apart) {
            kept.push(f);
        }
    }
    kept.into_iter()
        .map(|(score, r, c, left, forward)| {
            let ahead = grid.runs_on((r, c), left, forward);
            Arrow {
                along: from + (r as f64 + 0.5) * CELL,
                at: c as f64 * CELL - half,
                turns: if left { TURN_LEFT } else { TURN_RIGHT }
                    | if ahead { TURN_THROUGH } else { 0 },
                forward,
                weight: f64::from((score - 0.52) / 0.2).min(1.0),
            }
        })
        .collect()
}
