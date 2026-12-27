//! Flat shapes on a wall, e.g., of a mural.

use serde::Deserialize;

use super::{Elevation, Finish};
use crate::facades::Detail;
use crate::kit::{Builder, polygon, ring, triangulate};

/// Rings of points along the wall and up.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    finish: Finish,
    #[serde(default = "out")]
    out: f32,
    rings: Vec<Vec<[f32; 2]>>,
}

fn out() -> f32 {
    0.03
}

impl Elevation<'_> {
    pub fn shape(&self, b: &mut Builder, s: &Shape) {
        if self.d == Detail::Far {
            return;
        }
        let skin = self.skin(s.finish);
        for r in &s.rings {
            let (points, corners) = triangulate(&polygon(&ring(r)));
            for t in corners.as_chunks::<3>().0 {
                let at = |i: u32| {
                    let p = points[i as usize];
                    self.f.at(p.x, p.y, s.out)
                };
                b.tri(skin, t.map(at));
            }
        }
    }
}
