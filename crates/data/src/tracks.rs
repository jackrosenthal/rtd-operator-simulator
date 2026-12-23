//! Reports where trains of both directions share a track.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use rtd_core::geo;
use rtd_core::network::{Mode, Network};
use rtd_core::pack;
use rtd_core::world::RailGraph;

use crate::{geom, rails};

pub fn report(data: &Path) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let graph: RailGraph = pack::load(&data.join("pack/rails.bin"))?;
    let flat = |p: &[f32; 3]| DVec2::new(p[0] as f64, p[1] as f64);
    let lines: Vec<Vec<DVec2>> = graph
        .edges
        .iter()
        .map(|e| e.points.iter().map(flat).collect())
        .collect();
    let index = geom::index(lines.iter().enumerate().map(|(i, l)| (i as u32, &l[..])));
    // The nearest track beside an edge, and whether the track is on the left.
    let beside = |e: u32| {
        let l = &lines[e as usize];
        let cum = geom::cumulative(l);
        let (p, dir) = geom::point_at(l, &cum, cum[cum.len() - 1] / 2.0);
        index
            .locate(geom::around(p, rails::APART.end))
            .filter(|s| {
                let o = &graph.edges[s.id as usize];
                s.id != e
                    && o.kind == graph.edges[e as usize].kind
                    && !o.yard
                    && (s.b - s.a).normalize_or_zero().dot(dir).abs() > 0.97
            })
            .filter_map(|s| Some((s.id, rails::beside(p, dir, s.a, s.b)?)))
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(id, side)| (id, side > 0.0))
    };
    // Directions in which trains use each edge, over every line.
    let mut ways: HashMap<u32, u8> = HashMap::new();
    let mut routes: BTreeMap<&str, HashSet<u32>> = BTreeMap::new();
    // Meters, place, and number of shapes, by line and rough place.
    let mut gaps: BTreeMap<(&str, i32, i32), (f64, DVec2, u32)> = BTreeMap::new();
    let mut seen = HashSet::new();
    for p in &net.patterns {
        let r = &net.routes[p.route.ix()];
        if r.mode == Mode::Bus || !seen.insert((r.short_name.as_str(), p.shape)) {
            continue;
        }
        let shape = &net.shapes[p.shape.ix()];
        for l in &shape.legs {
            let Some(e) = l.edge else {
                let k = shape.dist.partition_point(|d| *d < l.start);
                let at = flat(&shape.path[k.min(shape.path.len() - 1)]);
                let cell = (at / 200.0).round();
                let gap = gaps
                    .entry((&r.short_name, cell.x as i32, cell.y as i32))
                    .or_insert((0.0, at, 0));
                gap.0 = gap.0.max(f64::from(l.end - l.start));
                gap.2 += 1;
                continue;
            };
            *ways.entry(e).or_default() |= 1 << u8::from(l.forward);
            routes.entry(&r.short_name).or_default().insert(e);
        }
    }
    // Trains keep right, so the opposing track is on their left.
    let wrong = |e: u32| {
        let forward = ways[&e] == 2;
        ways[&e] != 3 && beside(e).is_some_and(|(o, left)| ways.contains_key(&o) && left != forward)
    };
    println!("line  track km  shared km  beside another track  left-hand km");
    for (name, edges) in &routes {
        let km = |f: &dyn Fn(u32) -> bool| {
            let part = edges.iter().filter(|e| f(**e));
            part.fold(0.0, |s, &e| s + geom::length(&lines[e as usize])) / 1000.0
        };
        println!(
            "{name:4}  {:8.1}  {:9.1}  {:20.1}  {:12.1}",
            km(&|_| true),
            km(&|e| ways[&e] == 3),
            km(&|e| ways[&e] == 3 && beside(e).is_some()),
            km(&wrong)
        );
    }
    let at = |p: DVec2| {
        let (lat, lon) = geo::unproject(p);
        format!("{lat:.5},{lon:.5}")
    };
    let mut shared: Vec<u32> = ways.keys().copied().filter(|e| ways[e] == 3).collect();
    shared.sort_by_key(|&e| std::cmp::Reverse(geom::length(&lines[e as usize]) as u32));
    println!("longest shared edges");
    for &e in shared.iter().take(40) {
        let l = &lines[e as usize];
        let names: Vec<&str> = routes
            .iter()
            .filter(|(_, v)| v.contains(&e))
            .map(|(n, _)| *n)
            .collect();
        println!(
            "  {:6.0} m {} to {} {}{}",
            geom::length(l),
            at(l[0]),
            at(l[l.len() - 1]),
            names.join(" "),
            if beside(e).is_some() {
                ", beside a track"
            } else {
                ""
            }
        );
    }
    let mut left: Vec<u32> = ways.keys().copied().filter(|&e| wrong(e)).collect();
    left.sort_by_key(|&e| std::cmp::Reverse(geom::length(&lines[e as usize]) as u32));
    println!("longest edges with left-hand running");
    for &e in left.iter().take(25) {
        let l = &lines[e as usize];
        let names = routes.iter().filter(|(_, v)| v.contains(&e));
        let names: Vec<&str> = names.map(|(n, _)| *n).collect();
        let (a, b) = (at(l[0]), at(l[l.len() - 1]));
        println!("  {:6.0} m {a} to {b} {}", geom::length(l), names.join(" "));
    }
    println!("gaps off the graph");
    for ((name, ..), (len, p, n)) in gaps {
        if len > 1.0 {
            println!("  {name}: {len:.0} m at {}, on {n} shapes", at(p));
        }
    }
    Ok(())
}
