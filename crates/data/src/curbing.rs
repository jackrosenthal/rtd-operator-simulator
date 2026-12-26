//! Tells roads with curbs from those without, from DRCOG's pavement lines.

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::world::{NodeIx, RoadEdge};
use tracing::info;

use crate::curbs::{self, Curbs};
use crate::geom;
use crate::lanes;
use crate::pavement::{Lines, Shapes};
use crate::roads::{Roads, RoadsExt};
use crate::walks::{self, Survey, Walk};

/// Shortest stretch over which a street between two crossings may gain or lose
/// the curbs, in meters.
const LONG: f64 = 150.0;
/// Right and left, as factors of the way to the left.
const SIDES: [f64; 2] = [-1.0, 1.0];

/// Sets `RoadEdge::curb` on streets which the survey covers.  Streets without
/// curbs keep only surveyed sidewalks, drawn as footways of their own.
pub fn mark(roads: &mut Roads, outlines: &Shapes, lines: &Lines, surveyed: &Shapes) {
    /// Meters between an outline and the line drawn along the same edge.
    const SAME: f64 = 1.0;
    let wanted = |a: &RoadEdge| a.class.street() && !a.tunnel;
    let streets = roads.edges.iter().filter(|e| wanted(&e.attr));
    let near = curbs::cells(streets.map(|e| &e.pts[..]));
    let edges = Curbs::new(outlines, &near);
    let kinds = geom::index(lines.iter().flat_map(|(line, curb)| {
        line.windows(2)
            .filter(|w| near.contains(&curbs::cell((w[0] + w[1]) / 2.0)))
            .map(|w| (u32::from(*curb), w))
    }));
    let kind = |p: DVec2| {
        kinds
            .locate(geom::around(p, SAME))
            .map(|s| (geom::seg_dist(p, s.a, s.b).0, s.id == 1))
            .filter(|s| s.0 < SAME)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|s| s.1)
    };
    let ways = lanes::ways(roads);
    let index = curbs::index(&ways);
    let (mut found, sides): (Vec<Option<bool>>, Vec<[[usize; 2]; 2]>) = (0..ways.len())
        .into_par_iter()
        .map(|i| {
            let way = &ways[i];
            // Places without and with a curb, on the right and on the left.
            let mut sides = [[0; 2]; 2];
            if !wanted(way.attr) {
                return (None, sides);
            }
            let cum = geom::cumulative(way.pts);
            for (s, x) in curbs::sections(&edges, &ways, &index, i) {
                let (p, d) = geom::point_at(way.pts, &cum, s);
                for (side, at) in sides.iter_mut().zip([x.right, x.left]) {
                    if let Some(curb) = kind(p + geom::left(d) * at) {
                        side[usize::from(curb)] += 1;
                    }
                }
            }
            let walk = way.attr.sidewalk_left || way.attr.sidewalk_right;
            (verdict(sides, walk), sides)
        })
        .unzip();
    drop(ways);
    settle(roads, &mut found);
    let survey = Survey::new(roads, surveyed, &near);
    let seen: Vec<[Option<Walk>; 2]> = (0..found.len())
        .into_par_iter()
        .map(|i| {
            let e = &roads.edges[i];
            let walk = [e.attr.sidewalk_right, e.attr.sidewalk_left];
            [0, 1].map(|k| {
                let look = found[i] == Some(false) && walk[k];
                look.then(|| survey.beside(e, SIDES[k])).flatten()
            })
        })
        .collect();
    let [mut with, mut without, mut lost] = [0; 3];
    let mut apart = vec![];
    for (i, curb) in found.into_iter().enumerate() {
        let a = &mut roads.edges[i].attr;
        a.curb = curb;
        if curb == Some(false) {
            // A walk behind a curb outweighs the rest of the street.
            let raised =
                |k: usize| seen[i][k].is_some() && (a.bridge || sides[i][k][1] > sides[i][k][0]);
            let raised = raised(0) || raised(1);
            a.curb = Some(raised);
            lost += usize::from(a.sidewalk_left || a.sidewalk_right);
            lost -= usize::from(seen[i].iter().any(Option::is_some));
            [a.sidewalk_right, a.sidewalk_left] = seen[i].map(|w| raised && w.is_some());
            if !raised {
                let walks = SIDES.into_iter().zip(seen[i]);
                apart.extend(walks.filter_map(|(side, w)| Some((i, side, w?))));
            }
        }
        with += usize::from(a.curb == Some(true));
        without += usize::from(a.curb == Some(false));
    }
    let drawn = walks::draw(roads, &apart);
    info!(
        "{with} roads with curbs, and {without} without; {lost} lost a sidewalk, and \
         {drawn} sidewalks stand apart"
    );
}

/// Whether a road has curbs, from the number of places without and with one on
/// each side.  A sidewalk against the curb outweighs one bare side.
fn verdict(sides: [[usize; 2]; 2], walk: bool) -> Option<bool> {
    let [none, curb] = [0, 1].map(|k| sides[0][k] + sides[1][k]);
    match none + curb {
        0 => None,
        _ if walk => Some(!sides.iter().all(|s| s[0] > s[1])),
        _ => Some(curb >= none),
    }
}

/// Evens out short changes along each street between crossings.
fn settle(roads: &Roads, found: &mut [Option<bool>]) {
    let street = |e: u32| roads.edges[e as usize].attr.class.street();
    // The one street that goes on past a node.
    let next = |e: u32, n: NodeIx| {
        let on = &roads.nodes[n.ix()].edges;
        let mut others = on.iter().copied().filter(|&o| o != e && street(o));
        others.next().filter(|_| others.next().is_none())
    };
    let mut done = vec![false; found.len()];
    for first in 0..found.len() as u32 {
        if done[first as usize] || !street(first) {
            continue;
        }
        done[first as usize] = true;
        let a = &roads.edges[first as usize].attr;
        let [mut chain, after] = [a.from, a.to].map(|mut node| {
            let (mut e, mut out) = (first, vec![]);
            while let Some(o) = next(e, node).filter(|&o| !done[o as usize]) {
                done[o as usize] = true;
                let b = &roads.edges[o as usize].attr;
                node = if b.from == node { b.to } else { b.from };
                out.push(o);
                e = o;
            }
            out
        });
        chain.reverse();
        chain.push(first);
        chain.extend(after);
        let parts: Vec<_> = chain
            .iter()
            .map(|&e| {
                (
                    found[e as usize],
                    geom::length(&roads.edges[e as usize].pts),
                )
            })
            .collect();
        for (e, curb) in chain.into_iter().zip(steady(&parts)) {
            found[e as usize] = curb;
        }
    }
}

/// Gives stretches shorter than `LONG` the value of the stretch beside them.
/// Takes the value and the length of each part of a street, in order.
fn steady(parts: &[(Option<bool>, f64)]) -> Vec<Option<bool>> {
    type Run = (Option<bool>, f64, usize);
    let join = |runs: Vec<Run>| {
        runs.into_iter().fold(vec![], |mut out: Vec<Run>, r| {
            match out.last_mut() {
                Some(last) if last.0 == r.0 => (last.1, last.2) = (last.1 + r.1, last.2 + r.2),
                _ => out.push(r),
            }
            out
        })
    };
    let mut runs = join(parts.iter().map(|p| (p.0, p.1, 1)).collect());
    while runs.len() > 1 {
        let shortest = (0..runs.len()).min_by(|&a, &b| runs[a].1.total_cmp(&runs[b].1));
        let k = shortest.unwrap();
        if runs[k].1 >= LONG {
            break;
        }
        let beside = k.saturating_sub(1)..(k + 2).min(runs.len());
        let known = |i: usize| (runs[i].0.is_some(), runs[i].1);
        let from = beside
            .filter(|&i| i != k)
            .max_by(|&a, &b| known(a).partial_cmp(&known(b)).unwrap());
        runs[k].0 = runs[from.unwrap()].0;
        runs = join(runs);
    }
    runs.into_iter()
        .flat_map(|r| std::iter::repeat_n(r.0, r.2))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const YES: Option<bool> = Some(true);
    const NO: Option<bool> = Some(false);

    #[test]
    fn curbs_change_only_after_a_long_stretch() {
        assert_eq!(
            steady(&[(NO, 400.0), (YES, 40.0), (None, 30.0), (NO, 200.0)]),
            [NO; 4]
        );
        assert_eq!(
            steady(&[(YES, 200.0), (NO, 100.0), (NO, 90.0)]),
            [YES, NO, NO]
        );
        assert_eq!(steady(&[(NO, 30.0)]), [NO], "a short street");
    }

    #[test]
    fn a_sidewalk_keeps_the_curb_unless_both_sides_are_bare() {
        let half = [[9, 0], [2, 3]];
        assert_eq!(verdict(half, false), NO);
        assert_eq!(verdict(half, true), YES);
        assert_eq!(verdict([[9, 0], [5, 1]], true), NO);
        assert_eq!(verdict([[0; 2]; 2], true), None);
    }
}
