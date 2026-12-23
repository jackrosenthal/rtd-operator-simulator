//! Ground inside station buildings which buses drive through.  Elevation data
//! shows the plaza or the deck above, e.g., at Civic Center.

use glam::DVec2;
use tracing::info;

use crate::dem::Raster;
use crate::geom::{self, SegIndex};
use crate::osm::{Osm, Way};

/// Meters of busway inside a building which make a hall.
const LEAST: usize = 12;
/// Meters outside a mouth where the elevation data shows the road.
const CLEAR: usize = 8;
/// Meters between halls which stand side by side.
const GAP: f64 = 12.0;
/// Meters beside a busway which the ground in such a gap follows.
const LANE: f64 = 6.0;

fn busway(w: &Way) -> bool {
    let t = &w.tags;
    let private = t.is("highway", "busway") || t.is("access", "no") || t.is("access", "private");
    t.has("highway")
        && t.is("bus", "yes") | t.is("bus", "designated") | t.is("highway", "busway")
        && private
        && t.num("layer").unwrap_or(0.0) >= 0.0
}

/// Building with a busway inside.
struct Hall<'a> {
    ring: Vec<DVec2>,
    name: &'a str,
    /// Meters of busway inside.
    length: usize,
    /// Where a busway passes the wall, and the same busway farther outside.
    mouths: Vec<(DVec2, DVec2)>,
}

impl Hall<'_> {
    fn distance(&self, p: DVec2) -> f64 {
        if geom::contains(&self.ring, p) {
            return 0.0;
        }
        self.ring
            .windows(2)
            .map(|w| geom::seg_dist(p, w[0], w[1]).0)
            .fold(f64::MAX, f64::min)
    }
}

/// Lays the ground inside every hall between the ways in and out.  Halls which
/// stand side by side share a floor, as the deck reaches over the gap.
pub fn clear(dem: &mut Raster, osm: &Osm) {
    let lines: Vec<Vec<DVec2>> = osm
        .ways
        .iter()
        .filter(|w| w.nodes.len() > 1 && busway(w))
        .map(|w| every_meter(&osm.points(w)))
        .collect();
    let index = geom::index(
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i as u32, l.as_slice())),
    );
    let mut left: Vec<Hall> = osm
        .ways
        .iter()
        .filter(|w| w.closed())
        .filter_map(|w| hall(w, osm, &lines, &index))
        .collect();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut k = 0;
        while k < group.len() {
            let (near, rest) = left
                .into_iter()
                .partition(|h| joined(h, &group[k]) || joined(&group[k], h));
            left = rest;
            group.extend::<Vec<Hall>>(near);
            k += 1;
        }
        lay(dem, &group, &lines, &index);
    }
}

/// Whether a busway leaves `a` toward `b`.
fn joined(a: &Hall, b: &Hall) -> bool {
    a.mouths.iter().any(|m| b.distance(m.1) < GAP)
}

fn hall<'a>(w: &'a Way, osm: &Osm, lines: &[Vec<DVec2>], index: &SegIndex) -> Option<Hall<'a>> {
    let t = &w.tags;
    if !t.has("building") || t.is("building", "roof") || t.is("building", "no") {
        return None;
    }
    let ring = osm.points(w);
    let mut length = 0;
    let mut mouths = Vec::new();
    for i in near(index, geom::bounds(ring.iter().copied())) {
        let l = &lines[i as usize];
        let inside: Vec<bool> = l.iter().map(|p| geom::contains(&ring, *p)).collect();
        length += inside.iter().filter(|i| **i).count();
        for k in 1..l.len() {
            let out = match (inside[k - 1], inside[k]) {
                (false, true) => k.saturating_sub(CLEAR),
                (true, false) => (k - 1 + CLEAR).min(l.len() - 1),
                _ => continue,
            };
            mouths.push((l[k], l[out]));
        }
    }
    (length >= LEAST && !mouths.is_empty()).then(|| Hall {
        ring,
        name: t.get("name").unwrap_or("a building"),
        length,
        mouths,
    })
}

fn lay(dem: &mut Raster, group: &[Hall], lines: &[Vec<DVec2>], index: &SegIndex) {
    let street = |(i, h): (usize, &Hall)| {
        let others = group.iter().enumerate().filter(move |(j, _)| *j != i);
        let open = |out: DVec2| others.clone().all(|(_, o)| o.distance(out) >= GAP);
        h.mouths
            .iter()
            .filter(|m| open(m.1))
            .map(|m| (m.0, dem.at(m.1)))
            .collect::<Vec<_>>()
    };
    let mouths: Vec<(DVec2, f64)> = group.iter().enumerate().flat_map(street).collect();
    if mouths.is_empty() {
        return;
    }
    let all = geom::bounds(group.iter().flat_map(|h| h.ring.iter().copied()));
    let gap: Vec<DVec2> = near(index, all)
        .into_iter()
        .flat_map(|i| &lines[i as usize])
        .copied()
        .filter(|p| group.iter().filter(|h| h.distance(*p) < GAP).count() > 1)
        .collect();
    let floor = |p: DVec2| {
        let (sum, total) = mouths.iter().fold((0.0, 0.0), |s, m| {
            let k = 1.0 / p.distance_squared(m.0).max(1.0);
            (s.0 + m.1 * k, s.1 + k)
        });
        sum / total
    };
    let before = dem.at(geom::centroid(&group[0].ring));
    let ((lo, hi), cell) = (all, dem.cell);
    let (a, b) = ((lo / cell).ceil(), (hi / cell).floor());
    for j in a.y as i32..=b.y as i32 {
        for i in a.x as i32..=b.x as i32 {
            let p = DVec2::new(f64::from(i), f64::from(j)) * cell;
            if group.iter().any(|h| geom::contains(&h.ring, p))
                || gap.iter().any(|g| g.distance(p) < LANE)
            {
                dem.set(i, j, floor(p) as f32);
            }
        }
    }
    info!(
        "{} m of busway inside {}, whose floor moves by {:+.1} m",
        group.iter().map(|h| h.length).sum::<usize>(),
        group
            .iter()
            .map(|h| h.name)
            .collect::<Vec<_>>()
            .join(" and "),
        dem.at(geom::centroid(&group[0].ring)) - before
    );
}

fn near(index: &SegIndex, (lo, hi): (DVec2, DVec2)) -> Vec<u32> {
    let mut ids: Vec<u32> = index
        .locate(rstar::AABB::from_corners(lo.to_array(), hi.to_array()))
        .map(|s| s.id)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn every_meter(p: &[DVec2]) -> Vec<DVec2> {
    let cum = geom::cumulative(p);
    let total = cum[cum.len() - 1];
    (0..=total as usize)
        .map(|s| geom::point_at(p, &cum, s as f64).0)
        .collect()
}
