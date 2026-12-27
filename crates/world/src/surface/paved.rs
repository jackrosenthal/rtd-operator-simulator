//! The pavement around a place, for measuring how far wheels stay from its
//! edge.

use glam::DVec2;
use rtd_core::world::{EdgeIx, NodeIx};

use super::SurfaceBuilder;
use super::plan::{Contour, Region, shape, unsnap};
use super::ribbon::{Ribbon, drivable};

pub struct Paved {
    /// Edges of the pavement, which lies to their left.
    edges: Vec<(DVec2, DVec2)>,
}

impl SurfaceBuilder {
    /// Streets, driveways, and rounded corners within `radius` meters on one
    /// [`super::Sheet::part`].  Medians and islands in a street count as pavement.
    pub fn paved(&self, at: DVec2, radius: f64, part: u32) -> Paved {
        let g = &*self.roads;
        let near = self.near(at, radius, part);
        let streets = near.iter().map(|&e| self.outline(e, at));
        let ends = near.iter().map(|&e| &g.edges[e.ix()]);
        let mut nodes: Vec<NodeIx> = ends.flat_map(|e| [e.from, e.to]).collect();
        nodes.sort();
        nodes.dedup();
        let corners = nodes.iter().flat_map(|&n| self.corners(n, part, at));
        Paved::new(at, radius, streets.chain(corners.map(|c| c.outline)))
    }

    /// Like [`SurfaceBuilder::paved`], without ramps, slip lanes, and corners.
    pub fn streets(&self, at: DVec2, radius: f64, part: u32) -> Paved {
        let mut near = self.near(at, radius, part);
        near.retain(|e| !self.roads.edges[e.ix()].link);
        Paved::new(at, radius, near.iter().map(|&e| self.outline(e, at)))
    }

    fn near(&self, at: DVec2, radius: f64, part: u32) -> Vec<EdgeIx> {
        let class = |e: EdgeIx| self.roads.edges[e.ix()].class;
        let mut near = self.edges_within(at - radius, at + radius);
        near.retain(|&e| drivable(class(e)) && self.part(e) == part);
        near
    }

    fn outline(&self, e: EdgeIx, at: DVec2) -> Vec<DVec2> {
        let drift = self.drift(e);
        let r = Ribbon::new(&self.roads, e, at, &drift, |_| false)
            .paved(&self.roads.edges[e.ix()], &drift);
        r.outline(0..=r.p.len() - 1, 0.0, [0.05; 2])
    }
}

impl Paved {
    /// Joins outlines, whose points are relative to `origin`, and cuts them off
    /// at a square which reaches `radius` meters from there.
    pub fn new(origin: DVec2, radius: f64, outlines: impl IntoIterator<Item = Vec<DVec2>>) -> Self {
        /// Notches between the ends of streets are narrower than twice this.
        const NOTCH: f64 = 0.6;
        /// Square meters of the smallest island with a curb.
        const ISLAND: f64 = 20.0;
        let parts: Vec<Contour> = outlines.into_iter().map(shape).collect();
        let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let square = Region {
            contours: vec![shape(square.map(|p| DVec2::from(p) * radius))],
        };
        let closed = Region::union(&parts).offset(NOTCH).offset(-NOTCH);
        let mut edges = Vec::new();
        for c in &closed.and(&square).tidy(ISLAND, 0.02).contours {
            let p = c.iter().map(|&p| unsnap(p) + origin);
            edges.extend(p.clone().zip(p.cycle().skip(1)));
        }
        Self { edges }
    }

    /// The same pavement with the sign of `y` changed.
    pub fn mirrored(self) -> Self {
        let flip = |p: DVec2| DVec2::new(p.x, -p.y);
        let edges = self.edges.into_iter().map(|(a, b)| (flip(b), flip(a)));
        Self {
            edges: edges.collect(),
        }
    }

    /// Meters from `p` to the edge of the pavement; below 0 beyond the edge.
    pub fn gap(&self, p: DVec2) -> f64 {
        let (mut near, mut winding) = (f64::INFINITY, 0);
        for &(a, b) in &self.edges {
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
            near = near.min(p.distance_squared(a + d * t));
            if (a.y <= p.y) != (b.y <= p.y) && (d.perp_dot(p - a) > 0.0) == (d.y > 0.0) {
                winding += if d.y > 0.0 { 1 } else { -1 };
            }
        }
        let near = near.sqrt();
        if winding != 0 { near } else { -near }
    }

    /// Meters from `p` to the first edge toward the unit vector `dir`.
    pub fn reach(&self, p: DVec2, dir: DVec2) -> f64 {
        let hits = self.edges.iter().filter_map(|&(a, b)| {
            let d = b - a;
            let cross = dir.perp_dot(d);
            let t = (a - p).perp_dot(d) / cross;
            let u = (a - p).perp_dot(dir) / cross;
            (cross != 0.0 && t >= 0.0 && (0.0..=1.0).contains(&u)).then_some(t)
        });
        hits.fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_streets_are_one_pavement() {
        let rect = |w: f64, h: f64| {
            let p = [(-w, -h), (w, -h), (w, h), (-w, h)];
            p.map(DVec2::from).to_vec()
        };
        let at = DVec2::new(500.0, 300.0);
        let paved = Paved::new(at, 50.0, [rect(30.0, 4.0), rect(5.0, 30.0)]);
        let close = |a: f64, b: f64| assert!((a - b).abs() < 0.05, "{a} {b}");
        assert!(paved.gap(at) > 6.0);
        close(paved.gap(at + DVec2::new(20.0, 1.0)), 3.0);
        close(paved.gap(at + DVec2::new(20.0, 6.0)), -2.0);
        close(paved.reach(at + DVec2::new(20.0, 1.0), DVec2::NEG_Y), 5.0);
    }
}
