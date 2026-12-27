//! Gives the blocks of a street like lanes.  The width of the pavement alone
//! says little about parking, so blocks which are chosen one by one gain and lose
//! parking along the way, and the lanes beside the parking jump.

use std::collections::HashSet;

use rtd_core::world::*;
use rtd_world::surface::ribbon::travel;

use crate::geom;
use crate::lanes::{Fitted, reversed};
use crate::layout::{self, Street};
use crate::roads::{Roads, RoadsExt};

/// Cost of parking, a shoulder, or a center lane which begins or ends.
const SWITCH: f64 = 2.0;
/// Meters of street which count as much as one block does in `layout`.
const BLOCK: f64 = 80.0;
/// Meters either way over which lanes keep their width.
const REACH: f64 = 300.0;
/// Least cosine between blocks of one street.
const STRAIGHT: f64 = 0.9;
/// Most that a lane at the curb gives or takes, in meters.
const GIVE: f64 = 1.0;

/// Lanes for a block, seen in the direction of the walk along the street.
struct Choice {
    lanes: Vec<Lane>,
    cost: f64,
}

struct Block {
    edge: usize,
    flipped: bool,
    len: f64,
    class: RoadClass,
    /// Whether the lanes stay.
    known: bool,
    choices: Vec<Choice>,
}

/// The lanes from the first to the last one for traffic.
fn core(lanes: &[Lane]) -> std::ops::Range<usize> {
    let first = lanes.iter().position(|l| travel(l.kind)).unwrap_or(0);
    let last = lanes.iter().rposition(|l| travel(l.kind));
    first..last.map_or(0, |i| i + 1)
}

fn kinds(lanes: &[Lane]) -> Vec<(LaneKind, bool)> {
    lanes.iter().map(|l| (l.kind, l.forward)).collect()
}

fn switches(a: &[Lane], b: &[Lane]) -> f64 {
    let (x, y) = (core(a), core(b));
    let side = |l: &[Lane]| l.iter().map(|l| l.kind).collect::<Vec<_>>();
    let center = |l: &[Lane]| l.iter().any(|l| l.kind == LaneKind::CenterTurn);
    let changes = [
        side(&a[..x.start]) != side(&b[..y.start]),
        side(&a[x.end..]) != side(&b[y.end..]),
        center(a) != center(b),
    ];
    changes.into_iter().filter(|c| *c).count() as f64
}

/// The next block at a node.
fn next(roads: &Roads, joins: &[bool], i: usize, node: NodeIx) -> Option<usize> {
    let one_way = |e: &RoadEdge| {
        let mut lanes = e.lanes.iter().filter(|l| travel(l.kind));
        let first = lanes.next().map(|l| l.forward);
        lanes.all(|l| Some(l.forward) == first)
    };
    let best = |i: usize| {
        let e = &roads.edges[i].attr;
        let out = |i: usize| {
            let e = &roads.edges[i];
            away_from(&e.pts, e.attr.from == node)
        };
        let others = roads.nodes[node.ix()].edges.iter().map(|&j| j as usize);
        others
            .filter(|&j| {
                let o = &roads.edges[j].attr;
                j != i
                    && joins[j]
                    && o.from != o.to
                    && o.name == e.name
                    && o.class == e.class
                    && one_way(o) == one_way(e)
                    && (!one_way(e) || (o.from == node) != (e.from == node))
            })
            .map(|j| (-out(i).dot(out(j)), j))
            .filter(|x| x.0 > STRAIGHT)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    };
    best(i).filter(|&j| best(j) == Some(i))
}

fn away_from(pts: &[glam::DVec2], start: bool) -> glam::DVec2 {
    const LOOK: f64 = 15.0;
    let cum = geom::cumulative(pts);
    let total = cum[cum.len() - 1];
    let (end, far) = if start {
        (pts[0], LOOK.min(total))
    } else {
        (pts[pts.len() - 1], (total - LOOK).max(0.0))
    };
    (geom::point_at(pts, &cum, far).0 - end).normalize_or_zero()
}

/// Edges in the order of the street, and whether each runs the other way.
fn walk(roads: &Roads, joins: &[bool]) -> Vec<Vec<(usize, bool)>> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    let ends = |i: usize| {
        let e = &roads.edges[i].attr;
        [e.from, e.to]
    };
    let usable = |i: &usize| joins[*i] && ends(*i)[0] != ends(*i)[1];
    for first in (0..joins.len()).filter(usable) {
        if seen.contains(&first) {
            continue;
        }
        // Back to where the street begins, or once around.
        let (mut at, mut node) = (first, ends(first)[0]);
        while let Some(o) = next(roads, joins, at, node).filter(|&o| o != first) {
            let [a, b] = ends(o);
            node = if a == node { b } else { a };
            at = o;
        }
        let mut street = vec![];
        let mut now = Some(at);
        while let Some(i) = now.filter(|&i| seen.insert(i)) {
            let [a, b] = ends(i);
            let flipped = b == node;
            street.push((i, flipped));
            node = if flipped { a } else { b };
            now = next(roads, joins, i, node);
        }
        out.push(street);
    }
    out
}

/// The choice for each block which costs the street least.
fn pick(blocks: &[Block]) -> Vec<usize> {
    let mut sums: Vec<Vec<(f64, usize)>> = vec![];
    for (k, b) in blocks.iter().enumerate() {
        let weight = (b.len / BLOCK).clamp(0.2, 1.5);
        let each = b.choices.iter().map(|c| {
            let before = k.checked_sub(1).map(|p| {
                let all = blocks[p].choices.iter().zip(&sums[p]).enumerate();
                all.map(|(i, (o, s))| (s.0 + SWITCH * switches(&o.lanes, &c.lanes), i))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap_or((0.0, 0))
            });
            let (sum, from) = before.unwrap_or((0.0, 0));
            (sum + c.cost * weight, from)
        });
        sums.push(each.collect());
    }
    let mut picked = vec![0; blocks.len()];
    let Some(last) = sums.last() else {
        return picked;
    };
    let ends = last.iter().enumerate();
    let mut at = ends
        .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
        .map_or(0, |x| x.0);
    for k in (0..blocks.len()).rev() {
        picked[k] = at;
        at = sums[k][at].1;
    }
    picked
}

fn median(mut v: Vec<(f64, f64)>) -> Option<f64> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = v.iter().map(|x| x.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    v.into_iter()
        .find(|x| {
            sum += x.1;
            sum >= half
        })
        .map(|x| x.0)
}

/// Gives the lanes for traffic the widths in `usual`, and what lies beside them
/// the rest.
fn spread(lanes: &[Lane], usual: &[f64], class: RoadClass) -> Option<Vec<Lane>> {
    let mid = core(lanes);
    let total: f64 = lanes.iter().map(|l| f64::from(l.width)).sum();
    let mut widths: Vec<f64> = lanes.iter().map(|l| f64::from(l.width)).collect();
    widths[mid.clone()].copy_from_slice(usual);
    let mut rest = total - widths.iter().sum::<f64>();
    let limits = |i: usize| {
        let (least, most) = layout::limits(lanes[i].kind, class);
        // Lanes which were chosen beyond the limits may stay so.
        let w = f64::from(lanes[i].width);
        (least.min(w), most.max(w))
    };
    // Bike lanes give last.
    for bikes in [false, true] {
        for _ in 0..2 {
            let open: Vec<usize> = (0..lanes.len())
                .filter(|i| !mid.contains(i) && (lanes[*i].kind == LaneKind::Bike) == bikes)
                .filter(|&i| {
                    let (least, most) = limits(i);
                    if rest > 0.0 {
                        widths[i] < most
                    } else {
                        widths[i] > least
                    }
                })
                .collect();
            let each = rest / open.len().max(1) as f64;
            for i in open {
                let (least, most) = limits(i);
                let w = (widths[i] + each).clamp(least, most);
                rest -= w - widths[i];
                widths[i] = w;
            }
        }
    }
    let each = rest / 2.0;
    for i in [mid.start, mid.end - 1] {
        widths[i] += each;
    }
    let fits = |i: usize| {
        let (least, most) = limits(i);
        (least..=most).contains(&widths[i])
    };
    (each.abs() <= GIVE && fits(mid.start) && fits(mid.end - 1)).then(|| {
        let with = |(l, w): (&Lane, f64)| Lane {
            width: w as f32,
            ..*l
        };
        lanes.iter().zip(widths).map(with).collect()
    })
}

/// Lets blocks of a street agree on their lanes, where the pavement has room.
/// `streets` holds what `layout` needs for each edge whose lanes may change.
pub fn agree(roads: &Roads, fitted: &mut [Option<Fitted>], streets: &[Option<Street>]) {
    let joins: Vec<bool> = roads
        .edges
        .iter()
        .zip(&*fitted)
        .map(|(e, f)| {
            let a = &e.attr;
            let lanes = f.as_ref().map(|f| &f.0);
            a.class.street()
                && a.class != RoadClass::Motorway
                && !a.link
                && lanes.is_some_and(|l| l.iter().any(|l| travel(l.kind)))
        })
        .collect();
    let new: Vec<(usize, Vec<Lane>)> = {
        use rayon::prelude::*;
        let fitted = &*fitted;
        walk(roads, &joins)
            .into_par_iter()
            .filter(|s| s.len() > 1)
            .flat_map_iter(|street| {
                let blocks: Vec<Block> = street
                    .into_iter()
                    .filter_map(|(i, flipped)| {
                        let e = &roads.edges[i];
                        let now = &fitted[i].as_ref()?.0;
                        let turned = |lanes: &[Lane]| {
                            if flipped {
                                reversed(lanes)
                            } else {
                                lanes.to_vec()
                            }
                        };
                        let mut choices = vec![];
                        if let Some(street) = streets[i] {
                            let width = now.iter().map(|l| f64::from(l.width)).sum();
                            let all = layout::all(&e.attr.lanes, width, street);
                            choices.extend(all.into_iter().map(|o| Choice {
                                lanes: turned(&o.lanes),
                                cost: o.cost,
                            }));
                        }
                        let known = choices.is_empty();
                        if known {
                            choices.push(Choice {
                                lanes: turned(now),
                                cost: 0.0,
                            });
                        }
                        Some(Block {
                            edge: i,
                            flipped,
                            len: geom::length(&e.pts),
                            class: e.attr.class,
                            known,
                            choices,
                        })
                    })
                    .collect();
                settle(&blocks)
            })
            .collect()
    };
    for (i, lanes) in new {
        if let Some(f) = &mut fitted[i] {
            f.0 = lanes;
        }
    }
}

/// The lanes of the blocks which may change.
fn settle(blocks: &[Block]) -> Vec<(usize, Vec<Lane>)> {
    let picked = pick(blocks);
    let lanes: Vec<&Vec<Lane>> = blocks
        .iter()
        .zip(picked)
        .map(|(b, k)| &b.choices[k].lanes)
        .collect();
    let mut far = 0.0;
    let middles: Vec<f64> = blocks
        .iter()
        .map(|b| {
            far += b.len;
            far - b.len / 2.0
        })
        .collect();
    let mut out = vec![];
    for (k, b) in blocks.iter().enumerate().filter(|(_, b)| !b.known) {
        let mine = core(lanes[k]);
        let same = |j: &usize| kinds(&lanes[*j][core(lanes[*j])]) == kinds(&lanes[k][mine.clone()]);
        let near = |j: &usize| (middles[*j] - middles[k]).abs() < REACH;
        let near: Vec<usize> = (0..blocks.len()).filter(near).filter(same).collect();
        let usual: Option<Vec<f64>> = (0..mine.len())
            .map(|n| {
                let width = |&j: &usize| {
                    let l = &lanes[j][core(lanes[j]).start + n];
                    (f64::from(l.width), blocks[j].len)
                };
                median(near.iter().map(width).collect())
            })
            .collect();
        let new = usual.and_then(|u| spread(lanes[k], &u, b.class));
        let new = new.unwrap_or_else(|| lanes[k].clone());
        out.push((b.edge, if b.flipped { reversed(&new) } else { new }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(len: f64, width: f64) -> Block {
        let class = RoadClass::Secondary;
        let drive = |forward| Lane {
            kind: LaneKind::Drive,
            forward,
            width: 3.4,
            turns: 0,
        };
        let street = Street {
            class,
            fast: false,
            shared: false,
            parks: true,
            adds: [true; 2],
            fuller: None,
            doubt: [0.0; 2],
            unseen: [0.0; 2],
            guarded: [false; 2],
            turn_lane: 2.0,
            parted: false,
        };
        let all = layout::all(&[drive(false), drive(true)], width, street);
        let choices = all.into_iter().map(|o| Choice {
            lanes: o.lanes,
            cost: o.cost,
        });
        Block {
            edge: 0,
            flipped: false,
            len,
            class,
            known: false,
            choices: choices.collect(),
        }
    }

    #[test]
    fn a_narrower_block_keeps_the_parking_and_the_lanes_of_the_street() {
        let street = [12.2, 12.0, 10.7, 12.2].map(|w| block(90.0, w));
        let laid = settle(&street);
        let of = |k: usize| &laid[k].1;
        for k in 0..street.len() {
            assert_eq!(kinds(of(k)), kinds(of(0)), "block {k}");
            assert!((of(k)[1].width - of(0)[1].width).abs() < 0.2, "block {k}");
        }
        assert_eq!(of(0)[0].kind, LaneKind::Parking);
    }

    #[test]
    fn parking_ends_where_the_pavement_has_no_room() {
        let street = [12.2, 12.2, 6.8, 6.8].map(|w| block(90.0, w));
        let laid = settle(&street);
        assert_eq!(laid[1].1[0].kind, LaneKind::Parking);
        assert_eq!(laid[2].1.len(), 2);
    }
}
