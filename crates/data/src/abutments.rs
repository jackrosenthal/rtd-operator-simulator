//! Keeps the ends of bridges clear of the roads and tracks below.
//!
//! Mappers often end a bridge right beside the lower road or track.  The ground
//! holds one height at each spot, so an approach that reaches over the shoulder
//! below would sink.

use glam::DVec2;

use crate::geom;
use crate::rails::Rails;
use crate::roads::{Roads, RoadsExt};

/// From the lower road's pavement, or the end of the ties, to the abutment.
const CLEAR: f64 = 2.5;
/// Longest stretch of an approach to turn into deck.
const MOST: f64 = 45.0;

/// Lengthens bridges past what lies below, and returns how many ends moved.
pub fn retreat(roads: &mut Roads, rails: &Rails) -> usize {
    let first = roads.edges.len() as u32;
    let tracks = rails.edges.iter().enumerate();
    let tracks = tracks
        .filter(|(_, e)| !e.attr.bridge && !e.attr.tunnel)
        .map(|(i, e)| (first + i as u32, &e.pts[..]));
    let lower = geom::index(
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.class.drivable() && !e.attr.bridge && !e.attr.tunnel)
            .map(|(i, e)| (i as u32, &e.pts[..]))
            .chain(tracks),
    );
    let half = |r: &Roads, e: u32| {
        r.edges
            .get(e as usize)
            .map_or(1.5, |e| e.attr.width() as f64 / 2.0)
    };
    let mut moved = 0;
    let mut queue: Vec<u32> = (0..roads.nodes.len() as u32).rev().collect();
    while let Some(n) = queue.pop() {
        let node = &roads.nodes[n as usize];
        let &[a, b] = &node.edges[..] else { continue };
        let bridge = |e: u32| roads.edges[e as usize].attr.bridge;
        let (deck, land) = match (bridge(a), bridge(b)) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => continue,
        };
        let (d, l) = (&roads.edges[deck as usize], &roads.edges[land as usize]);
        if !d.attr.class.drivable() || !l.attr.class.drivable() || l.attr.tunnel || deck == land {
            continue;
        }
        let below: Vec<u32> = crossed(&d.pts, &lower)
            .into_iter()
            .filter(|&o| match roads.edges.get(o as usize) {
                Some(o) => {
                    let o = &o.attr;
                    o.layer < d.attr.layer && ![o.from.0, o.to.0].contains(&n)
                }
                None => rails.edges[(o - first) as usize].layer < d.attr.layer,
            })
            .collect();
        if below.is_empty() {
            continue;
        }
        // Outward from the bridge.
        let mut line = l.pts.clone();
        let backward = l.attr.to.0 == n;
        if backward {
            line.reverse();
        }
        let cum = geom::cumulative(&line);
        let total = cum[cum.len() - 1];
        let wide = half(roads, land);
        let over = |s: f64| {
            let (p, t) = geom::point_at(&line, &cum, s);
            [-1.0, 0.0, 1.0].iter().any(|k| {
                let q = p + geom::left(t) * (k * wide);
                lower.locate(geom::around(q, 24.0)).any(|s| {
                    below.contains(&s.id)
                        && geom::seg_dist(q, s.a, s.b).0 < half(roads, s.id) + CLEAR
                })
            })
        };
        let mut need = 0.0;
        while need < MOST.min(total) && over(need) {
            need += 1.0;
        }
        if need == 0.0 || need >= MOST {
            continue;
        }
        moved += 1;
        if need + 4.0 > total {
            let layer = d.attr.layer;
            let l = &mut roads.edges[land as usize].attr;
            (l.bridge, l.layer) = (true, layer);
            queue.push(if backward { l.from.0 } else { l.to.0 });
            continue;
        }
        let (at, _) = geom::point_at(&line, &cum, need);
        let cut = cum.partition_point(|&c| c < need);
        let mut deck_side: Vec<DVec2> = line[1..cut].to_vec();
        deck_side.push(at);
        let mut rest = vec![at];
        rest.extend(line[cut..].iter().filter(|p| p.distance(at) > 0.05));
        if backward {
            rest.reverse();
        }
        roads.edges[land as usize].pts = rest;
        let d = &mut roads.edges[deck as usize];
        if d.attr.to.0 == n {
            d.pts.extend(deck_side);
        } else {
            deck_side.reverse();
            deck_side.extend(&d.pts);
            d.pts = deck_side;
        }
        roads.nodes[n as usize].p = at;
    }
    moved
}

/// Lines which `p` crosses.
fn crossed(p: &[DVec2], index: &geom::SegIndex) -> Vec<u32> {
    let mut out = Vec::new();
    for w in p.windows(2) {
        let (mid, r) = ((w[0] + w[1]) / 2.0, w[0].distance(w[1]) / 2.0);
        for s in index.locate(geom::around(mid, r + 0.1)) {
            let (d, e) = (w[1] - w[0], s.b - s.a);
            let det = d.perp_dot(e);
            if det.abs() < 1e-9 {
                continue;
            }
            let (t, u) = (
                (s.a - w[0]).perp_dot(e) / det,
                (s.a - w[0]).perp_dot(d) / det,
            );
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) && !out.contains(&s.id) {
                out.push(s.id);
            }
        }
    }
    out
}
