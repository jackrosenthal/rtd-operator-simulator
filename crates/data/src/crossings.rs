//! Lists junctions, and those so close together that queues reach from one
//! into the next.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use rtd_core::geo;
use rtd_core::pack;
use rtd_core::world::*;

use crate::roads::RoadsExt;

/// Junctions closer than this leave no room for a bus between them, in meters.
const CLOSE: f64 = 45.0;

fn street(e: &RoadEdge) -> bool {
    e.class.street() || e.class == RoadClass::Busway
}

fn describe(g: &RoadGraph, i: usize) -> String {
    let j = &g.junctions[i];
    let (lat, lon) = geo::unproject(DVec2::new(j.center[0] as f64, j.center[1] as f64));
    let edges = j.nodes.iter().flat_map(|n| &g.nodes[n.ix()].edges);
    let names: BTreeSet<String> = edges
        .map(|e| &g.edges[e.ix()])
        .filter(|e| street(e))
        .map(|e| {
            let name = e.name.map_or("-", |n| &g.names[n as usize]);
            format!("{name}{}", if e.link { " (link)" } else { "" })
        })
        .collect();
    let names: Vec<String> = names.into_iter().collect();
    format!(
        "J{i} {:?} {lat:.6},{lon:.6} {} nodes: {}",
        j.control,
        j.nodes.len(),
        names.join(" / ")
    )
}

/// Pairs of junctions joined by a short stretch of street, with the meters
/// between them.
fn pairs(g: &RoadGraph) -> BTreeMap<(usize, usize), f64> {
    let mut out = BTreeMap::new();
    for (n, node) in g.nodes.iter().enumerate() {
        let Some(j) = node.junction else { continue };
        for &e in node.edges.iter().filter(|e| street(&g.edges[e.ix()])) {
            let (mut at, mut e, mut len) = (n, e, 0.0);
            for _ in 0..8 {
                let edge = &g.edges[e.ix()];
                let step = |w: &[[f32; 3]]| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]);
                len += edge.points.windows(2).map(step).sum::<f32>() as f64;
                at = if edge.from.ix() == at {
                    edge.to
                } else {
                    edge.from
                }
                .ix();
                if len > CLOSE {
                    break;
                }
                if let Some(k) = g.nodes[at].junction {
                    if k != j {
                        let key = (j.ix().min(k.ix()), j.ix().max(k.ix()));
                        let best = out.entry(key).or_insert(len);
                        *best = best.min(len);
                    }
                    break;
                }
                let on = g.nodes[at].edges.iter();
                match on.copied().find(|&o| o != e && street(&g.edges[o.ix()])) {
                    Some(o) => e = o,
                    None => break,
                }
            }
        }
    }
    out
}

pub fn report(data: &Path, near: Option<(DVec2, f64)>) -> Result<()> {
    let g: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
    let inside = |j: usize| {
        let c = g.junctions[j].center;
        near.is_none_or(|(p, r)| DVec2::new(c[0] as f64, c[1] as f64).distance(p) < r)
    };
    if near.is_some() {
        for j in (0..g.junctions.len()).filter(|&j| inside(j)) {
            println!("{}", describe(&g, j));
        }
    }
    let all = pairs(&g);
    println!("close pairs");
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for (&(a, b), len) in all.iter().filter(|p| inside(p.0.0) && inside(p.0.1)) {
        let kind = |j: usize| format!("{:?}", g.junctions[j].control);
        let mut k = [kind(a), kind(b)];
        k.sort();
        *kinds.entry(k.join(" beside ")).or_default() += 1;
        if near.is_some() {
            println!(
                "  {len:.0} m\n    {}\n    {}",
                describe(&g, a),
                describe(&g, b)
            );
        }
    }
    for (k, n) in kinds {
        println!("  {n} {k}");
    }
    Ok(())
}
