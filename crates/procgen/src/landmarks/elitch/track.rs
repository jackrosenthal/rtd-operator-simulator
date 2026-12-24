//! Surveyed center lines, and what all coasters share.

use std::sync::OnceLock;

use glam::Vec3;
use rtd_core::assets;
use serde::Deserialize;

use super::Park;
use crate::kit::{Skin, segment};
use crate::landmarks::Stage;
use crate::landmarks::show::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Track {
    id: String,
    closed: bool,
    at: Vec<i32>,
    up: Vec<i32>,
}

#[derive(Deserialize)]
struct File {
    track: Vec<Track>,
}

pub fn path(park: &Park, id: &str) -> Path {
    static FILE: OnceLock<File> = OnceLock::new();
    let file = FILE.get_or_init(|| assets::load("landmarks/elitch/tracks.toml").expect("tracks"));
    let t = file.track.iter().find(|t| t.id == id).expect("a track");
    let vectors = |v: &[i32], k: f32| -> Vec<Vec3> {
        let v = v.as_chunks::<3>().0;
        v.iter()
            .map(|c| Vec3::from(c.map(|c| c as f32)) * k)
            .collect()
    };
    let shift = |p: Vec3| park.at(p.x, p.y).extend(p.z);
    let points = vectors(&t.at, 0.01).into_iter().map(shift).collect();
    Path::new(points, vectors(&t.up, 0.001), t.closed)
}

/// Meters along the path to the point closest to a place.
pub fn nearest(path: &Path, p: Vec3) -> f32 {
    let i = (0..path.points.len())
        .min_by(|&a, &b| {
            let d = |i: usize| path.points[i].distance_squared(p);
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(0);
    path.along[i]
}

/// Equal parts of a path, about `length` long.
pub fn chunks(path: &Path, length: f32) -> Vec<[f32; 2]> {
    let n = (path.length() / length).round().max(1.0);
    let at = |i: f32| path.length() * i / n;
    (0..n as u32)
        .map(|i| [at(i as f32), at(i as f32 + 1.0)])
        .collect()
}

/// Places between `from` and `to`, both included, about `step` apart.
pub fn steps([from, to]: [f32; 2], step: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) / step).round().max(1.0) as u32;
    (0..=n).map(move |i| from + (to - from) * i as f32 / n as f32)
}

/// Line beside the track: `side` to the right, and `rise` toward the riders'
/// heads.
pub fn beside(path: &Path, range: [f32; 2], step: f32, side: f32, rise: f32) -> Vec<Vec3> {
    steps(range, step)
        .map(|u| {
            let (p, dir, up) = path.frame(u);
            p + dir.cross(up) * side + up * rise
        })
        .collect()
}

/// Whether a member would block trains elsewhere on the track than at `here`
/// meters.  Riders need the space between `below` and `above` the track.
pub fn clears(
    path: &Path,
    here: f32,
    [a, b]: [Vec3; 2],
    [below, above]: [f32; 2],
    room: f32,
) -> bool {
    let (p, q) = (a.truncate(), b.truncate());
    let flat = p.distance(q);
    path.points.iter().zip(&path.along).all(|(t, &along)| {
        let mut apart = (along - here).abs();
        if path.closed {
            apart = apart.min(path.length() - apart);
        }
        if apart < 9.0 {
            return true;
        }
        if flat < 0.3 {
            let (lo, hi) = (a.z.min(b.z), a.z.max(b.z));
            return t.truncate().distance(p) > room || lo > t.z + above || hi < t.z + below;
        }
        let (d, u) = segment(t.truncate(), p, q);
        let z = a.z + (b.z - a.z) * u.clamp(0.0, 1.0);
        d > room || z > t.z + above || z < t.z + below
    })
}

/// Rows of seats with riders' restraints, between `x0` and `x1` in a car's
/// frame.
pub fn seats(s: &mut Stage, color: Skin, [x0, x1]: [f32; 2], rows: u32, z: f32) {
    for i in 0..rows {
        let x = x0 + (x1 - x0) * (i as f32 + 0.5) / rows as f32;
        for y in [-0.32, 0.32] {
            let c = Vec3::new(x, y, z);
            s.b.cuboid(
                color,
                c - Vec3::new(0.3, 0.24, 0.0),
                c + Vec3::new(-0.12, 0.24, 0.85),
            );
        }
    }
}
