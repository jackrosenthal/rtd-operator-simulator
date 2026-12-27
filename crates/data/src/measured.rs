//! Keeps roads whose lanes were measured by hand as measured.

use std::collections::HashSet;

use glam::DVec2;
use rtd_core::world::{Lane, NodeIx};

use crate::geom;
use crate::roads::Roads;

/// Meters over which a road bends toward the end of a measured one.
const BEND: f64 = 40.0;

/// A copy of the measured roads.
pub struct Measured(Vec<(usize, Vec<Lane>, Vec<DVec2>)>);

impl Measured {
    pub fn new(roads: &Roads, ways: &HashSet<i64>) -> Self {
        let edges = roads.edges.iter().enumerate();
        let mine = edges.filter(|(_, e)| ways.contains(&e.way));
        Self(
            mine.map(|(i, e)| (i, e.attr.lanes.clone(), e.pts.clone()))
                .collect(),
        )
    }

    /// Puts the roads back, together with the ends of the roads which meet them.
    pub fn restore(self, roads: &mut Roads) {
        for (i, lanes, pts) in self.0 {
            let edge = &mut roads.edges[i];
            edge.attr.lanes = lanes;
            let ends = [(edge.attr.from, pts[0]), (edge.attr.to, pts[pts.len() - 1])];
            edge.pts = pts;
            for (n, p) in ends {
                move_node(roads, n, p);
            }
        }
    }
}

/// Moves a node, together with the ends of the roads there which end elsewhere.
pub fn move_node(roads: &mut Roads, n: NodeIx, p: DVec2) {
    let node = &mut roads.nodes[n.ix()];
    let by = p - node.p;
    node.p = p;
    for &j in &node.edges {
        let e = &mut roads.edges[j as usize];
        if e.attr.from == n && e.pts[0] != p {
            bend(&mut e.pts, by);
        }
        if e.attr.to == n && e.pts[e.pts.len() - 1] != p {
            e.pts.reverse();
            bend(&mut e.pts, by);
            e.pts.reverse();
        }
    }
}

/// Moves the start of a line, and less and less of what follows.
fn bend(line: &mut [DVec2], by: DVec2) {
    let cum = geom::cumulative(line);
    let far = BEND.min(cum[cum.len() - 1]).max(0.1);
    for (p, s) in line.iter_mut().zip(cum) {
        let t = (1.0 - s / far).max(0.0);
        *p += by * t * t * (3.0 - 2.0 * t);
    }
}
