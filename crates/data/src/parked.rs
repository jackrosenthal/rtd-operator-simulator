//! Curbs where cars were seen to park, from `assets/traffic/parked.csv`.

use std::collections::HashMap;

use glam::DVec2;
use rtd_core::geo;

const TABLE: &str = include_str!("../../../assets/traffic/parked.csv");
/// Meters of a cell of the index.
const CELL: f64 = 100.0;

struct Stretch {
    middle: DVec2,
    along: DVec2,
    half: f64,
    /// Percent of full spaces at noon, left and right.
    full: [f64; 2],
}

pub struct Parked(HashMap<(i32, i32), Vec<Stretch>>);

fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor().as_ivec2();
    (c.x, c.y)
}

impl Parked {
    pub fn new() -> Self {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for l in TABLE.lines().skip(1) {
            let v: Vec<f64> = l.split(',').filter_map(|v| v.parse().ok()).collect();
            let [lat, lon, heading, length, left, right, _, photos] = v[..] else {
                continue;
            };
            // Without a photo, the shares come from a model alone.
            if photos == 0.0 {
                continue;
            }
            let middle = geo::project(lat, lon);
            let (east, north) = heading.to_radians().sin_cos();
            let stretch = Stretch {
                middle,
                along: DVec2::new(east, north),
                half: length / 2.0,
                full: [left, right],
            };
            cells.entry(cell(middle)).or_default().push(stretch);
        }
        Self(cells)
    }

    /// Percent of full spaces to the left and to the right of `p`, going along
    /// `d`, where someone counted.
    pub fn at(&self, p: DVec2, d: DVec2) -> Option<[f64; 2]> {
        /// Meters between the street in the count and on the map.
        const ASIDE: f64 = 9.0;
        let (x, y) = cell(p);
        let near = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j)));
        let found = near
            .filter_map(|c| self.0.get(&c))
            .flatten()
            .filter_map(|s| {
                let v = p - s.middle;
                let aside = v.perp_dot(s.along).abs();
                let past = (v.dot(s.along).abs() - s.half).max(0.0);
                let same = s.along.dot(d).abs() > 0.9 && aside < ASIDE && past < 30.0;
                same.then_some((aside + past, s))
            });
        let (_, s) = found.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let [left, right] = s.full;
        Some(if s.along.dot(d) > 0.0 {
            [left, right]
        } else {
            [right, left]
        })
    }
}
