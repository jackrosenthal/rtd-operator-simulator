//! Beds of mapped streams, cut into the terrain.

use glam::DVec2;
use rtd_core::world::{LineKind, Tile};

use super::field::elevation;
use super::ribbon::{cumulative, normals, smooth, xy};

/// Stream within a tile.  Positions are relative to the tile.
#[derive(Clone, Debug)]
pub struct Creek {
    pub p: Vec<DVec2>,
    /// Unit left normals.
    pub n: Vec<DVec2>,
    /// Surface of the water.
    pub z: Vec<f64>,
    /// Half the water's width.
    pub half: f64,
    pub dry: bool,
}

const STEP: f64 = 4.0;
/// Width of the bank, and the water's depth.
const BANK: f64 = 2.4;
pub const DEPTH: f64 = 0.55;

/// Steeper beds in the mountains stay dry for most of the year.
const GULCH: f64 = 0.14;

/// `height` tells the height of the land where the tile's terrain is too coarse.
pub fn creeks(tile: &Tile, height: Option<&dyn Fn(DVec2) -> f64>) -> Vec<Creek> {
    let origin = tile.id.origin();
    let mountains = height.is_some();
    tile.lines
        .iter()
        .filter_map(|l| {
            let LineKind::Stream { dry } = l.kind else {
                return None;
            };
            let line: Vec<DVec2> = l.points.iter().map(|&p| xy(p) - origin).collect();
            let height = |p| height.map_or_else(|| elevation(&tile.terrain, p), |h| h(p));
            let creek = Creek {
                dry,
                ..creek(&line, height)?
            };
            // Gulches carry water for a few days in spring.
            let fall = (creek.z[0] - creek.z[creek.z.len() - 1]).abs();
            let length = cumulative(&creek.p).last().copied()?;
            (!mountains || fall < GULCH * length).then_some(creek)
        })
        .collect()
}

fn creek(line: &[DVec2], height: impl Fn(DVec2) -> f64) -> Option<Creek> {
    let s = cumulative(line);
    let len = s[s.len() - 1];
    if len < 6.0 {
        return None;
    }
    let count = (len / STEP).ceil() as usize;
    let mut p: Vec<DVec2> = (0..=count)
        .map(|i| {
            let d = len * i as f64 / count as f64;
            let k = s.partition_point(|&x| x <= d).clamp(1, s.len() - 1);
            line[k - 1].lerp(line[k], (d - s[k - 1]) / (s[k] - s[k - 1]).max(1e-6))
        })
        .collect();
    let n = normals(&p);
    // Maps and terrain disagree by a few meters, so look for the lowest ground.
    let mut shift: Vec<f64> = (0..=count)
        .map(|i| {
            if i == 0 || i == count {
                return 0.0;
            }
            (-6..=6)
                .map(|k| {
                    let o = k as f64 * 1.5;
                    (height(p[i] + n[i] * o) + o.abs() * 0.06, o)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(0.0, |x| x.1)
        })
        .collect();
    let ease = |v: &mut [f64], rounds: usize| {
        for _ in 0..rounds {
            for i in 1..count {
                v[i] = (v[i - 1] + 2.0 * v[i] + v[i + 1]) / 4.0;
            }
        }
    };
    ease(&mut shift, 4);
    for i in 0..=count {
        p[i] += n[i] * shift[i];
    }
    let mut z: Vec<f64> = p.iter().map(|&q| height(q)).collect();
    ease(&mut z, 3);
    let grade = (z[0] - z[count]).abs() / len;
    // Creeks in the mountains are wide, and gulches run steeply.
    let half = if z[0] > 1700.0 {
        3.6 - 2.8 * ((grade - 0.09) / 0.08).clamp(0.0, 1.0)
    } else {
        1.3
    };
    Some(Creek {
        n: normals(&p),
        p,
        z,
        half,
        dry: false,
    })
}

impl Creek {
    /// Ground at `p` where the terrain lies at `z`.
    pub(super) fn carve(&self, p: DVec2, z: f64) -> f64 {
        use rtd_core::geo::TILE_SIZE;
        let reach = self.half + BANK;
        let mut best = (f64::MAX, 0.0);
        for i in 1..self.p.len() {
            let (a, d) = (self.p[i - 1], self.p[i] - self.p[i - 1]);
            if p.distance_squared(a) > (reach + STEP * 2.0).powi(2) {
                continue;
            }
            let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let far = p.distance(a + d * t);
            if far < best.0 {
                best = (far, self.z[i - 1] + (self.z[i] - self.z[i - 1]) * t);
            }
        }
        if best.0 >= reach {
            return z;
        }
        // Neighbors know only their parts of the stream.
        let border = p.min_element().min(TILE_SIZE - p.max_element());
        let w = smooth((reach - best.0) / BANK) * smooth(border / 3.0);
        z + ((best.1 - DEPTH).min(z) - z) * w
    }

    /// Points that shape the bed.
    pub(super) fn points(&self) -> impl Iterator<Item = DVec2> {
        let o = [0.0, self.half * 0.98, self.half + BANK];
        (0..self.p.len()).flat_map(move |i| {
            o.into_iter()
                .flat_map(move |o| [self.p[i] + self.n[i] * o, self.p[i] - self.n[i] * o])
        })
    }
}
