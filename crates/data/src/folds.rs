//! Finds shapes which run back over themselves.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use rtd_core::geo;
use rtd_core::network::{Mode, Network, Shape};
use rtd_core::pack;
use rtd_core::world::{RailGraph, RoadGraph};

/// Meters after which a path that comes back to itself counts as a fold.  A
/// bus takes longer to turn around.
const LENGTH: std::ops::Range<f64> = 12.0..60.0;
const NEAR: f64 = 3.0;

/// Where a path runs back over itself, as distances along the path.
pub fn find(shape: &Shape) -> Vec<(f64, f64)> {
    let p = |i: usize| DVec2::new(shape.path[i][0] as f64, shape.path[i][1] as f64);
    let d = |i: usize| shape.dist[i] as f64;
    let mut out: Vec<(f64, f64)> = Vec::new();
    for i in 0..shape.path.len() {
        if out.last().is_some_and(|o| d(i) < o.1) {
            continue;
        }
        let back = (i + 1..shape.path.len())
            .skip_while(|&k| d(k) - d(i) < LENGTH.start)
            .take_while(|&k| d(k) - d(i) < LENGTH.end)
            .find(|&k| p(k).distance(p(i)) < NEAR);
        out.extend(back.map(|k| (d(i), d(k))));
    }
    out
}

pub fn report(data: &Path, legs: bool) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let roads: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
    let rails: RailGraph = pack::load(&data.join("pack/rails.bin"))?;
    let mut places: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, s) in net.shapes.iter().enumerate() {
        let Some(p) = net.patterns.iter().find(|p| p.shape.ix() == i) else {
            continue;
        };
        let r = &net.routes[p.route.ix()];
        for (a, b) in find(s) {
            let k = s.dist.partition_point(|d| (*d as f64) < a);
            let (lat, lon) = geo::unproject(DVec2::new(s.path[k][0] as f64, s.path[k][1] as f64));
            let list = places.entry(format!("{lat:.4},{lon:.4}")).or_default();
            list.push(format!("{} {} at {a:.0} m", r.short_name, s.id));
            if !legs || list.len() > 1 {
                continue;
            }
            println!(
                "{lat:.5},{lon:.5} {} shape {} {a:.0}..{b:.0} m",
                r.short_name, s.id
            );
            for l in &s.legs {
                if (l.end as f64) < a - 25.0 || l.start as f64 > b + 25.0 {
                    continue;
                }
                let text = match (l.edge, r.mode) {
                    (None, _) => "off the graph".to_owned(),
                    (Some(e), Mode::Bus) => {
                        let e = &roads.edges[e as usize];
                        let name = e.name.map_or("-", |n| &roads.names[n as usize]);
                        format!("{name} {:?} n{}-n{}", e.class, e.from.0, e.to.0)
                    }
                    (Some(e), _) => {
                        let e = &rails.edges[e as usize];
                        format!("{:?} n{}-n{}", e.kind, e.from.0, e.to.0)
                    }
                };
                let way = if l.forward { "along" } else { "against" };
                println!("  {:.1}..{:.1} {way} {text}", l.start, l.end);
            }
        }
    }
    println!("{} folds", places.values().map(Vec::len).sum::<usize>());
    for (at, v) in places {
        println!("  {at} ({}): {}", v.len(), v[..v.len().min(4)].join(", "));
    }
    Ok(())
}
