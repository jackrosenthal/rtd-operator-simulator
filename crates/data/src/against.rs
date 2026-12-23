//! Lists the roads that bus paths take against traffic.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use rtd_core::geo;
use rtd_core::network::Mode;
use rtd_core::world::*;

use crate::curbs::{Survey, describe};

#[derive(Default)]
struct Row {
    meters: f64,
    trips: u32,
    routes: BTreeSet<String>,
}

/// Prints each road with meters, weekday trips, and routes, busiest first.
pub fn report(data: &Path) -> Result<()> {
    let Survey { net, graph, .. } = &Survey::load(data)?;
    let mut trips = vec![0; net.patterns.len()];
    for t in &net.trips {
        trips[t.pattern.ix()] += u32::from(net.services[t.service.ix()].weekdays[1]);
    }
    let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
    for (p, n) in net.patterns.iter().zip(trips) {
        let route = &net.routes[p.route.ix()];
        if n == 0 || route.mode != Mode::Bus {
            continue;
        }
        let shape = &net.shapes[p.shape.ix()];
        let mut seen: BTreeMap<u32, f64> = BTreeMap::new();
        for l in &shape.legs {
            let (Some(e), forward) = (l.edge, l.forward) else {
                continue;
            };
            let edge = &graph.edges[e as usize];
            let open = |l: &Lane| l.forward == forward && l.kind != LaneKind::Parking;
            if !edge.lanes.iter().any(open) {
                *seen.entry(e).or_default() += f64::from(l.end - l.start);
            }
        }
        for (e, meters) in seen {
            let row = rows.entry(e).or_default();
            row.meters = row.meters.max(meters);
            row.trips += n;
            row.routes.insert(route.short_name.clone());
        }
    }
    let mut rows: Vec<(u32, Row)> = rows.into_iter().collect();
    rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.trips));
    println!("lat,lon\tmeters\ttrips\troutes\tclass\tname\tlanes");
    for (e, r) in rows {
        let edge = &graph.edges[e as usize];
        let p = edge.points[edge.points.len() / 2];
        let (lat, lon) = geo::unproject(DVec2::new(p[0].into(), p[1].into()));
        println!(
            "{lat:.5},{lon:.5}\t{:.0}\t{}\t{}\t{:?}\t{}\t{}",
            r.meters,
            r.trips,
            r.routes.into_iter().collect::<Vec<_>>().join(" "),
            edge.class,
            edge.name.map_or("", |n| &graph.names[n as usize]),
            describe(&edge.lanes),
        );
    }
    Ok(())
}
