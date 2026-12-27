//! Corrects lanes from `assets/network`, and fits roads between the curbs that
//! DRCOG traced.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use glam::{DMat2, DVec2};
use rayon::prelude::*;
use rtd_core::geo;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{FAST, taper, travel};
use serde::Deserialize;
use tracing::{info, warn};

use crate::blocks;
use crate::build;
use crate::busways;
use crate::curbs::{self, Curbs, Way, cells};
use crate::geom;
use crate::layout::{self, Street};
use crate::osm::Osm;
use crate::parked::Parked;
use crate::pavement::{self, Shapes};
use crate::roads::{Roads, RoadsExt};
use crate::{paving, shoulders};

const REVIEWED: &str = include_str!("../../../assets/network/lane-corrections.toml");
const SURVEYED: &str = include_str!("../../../assets/network/lanes-surveyed.tsv");

/// Meters from the end of an edge within which a correction covers the rest.
const SNAP: f64 = 9.0;
/// Farthest that a road moves sideways to the middle of the pavement.
const MOST: f64 = 5.0;
/// Roads shorter than this many meters only follow their ends.
const SHORT: f64 = 20.0;
/// Longest piece at a corner which takes the lanes of the street behind.
const CORNER_PIECE: f64 = 25.0;
/// Cosine of the least turn of a bend at a corner, 20 degrees.
const BEND: f64 = 0.94;
/// Widest lane in such a bend, in meters.
const WIDEST: f64 = 6.0;
/// Most that the ends of a road move apart, for each meter between them.
const SKEW: f64 = 0.2;
/// Percent of full spaces which show that cars park at a curb, and the same on
/// a busier street than a collector, where cars also wait for signals.
const PARKED: [f64; 2] = [5.0, 15.0];
/// Most times to undo the fit of roads which overlap.
const ROUNDS: usize = 5;

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    lanes: Vec<Entry>,
}

/// Lanes along part of one street.  Entries also give their `source` and
/// `place` for reviewers.
#[derive(Clone, Debug, Deserialize)]
struct Entry {
    /// Empty for streets without a name.
    street: String,
    /// Latitude and longitude, on the street.
    from: [f64; 2],
    to: [f64; 2],
    /// Left to right as seen on the way from `from` to `to`; see `parse`.
    lanes: String,
    /// The curbs moved since DRCOG drew the outlines of the pavement.
    #[serde(default)]
    rebuilt: bool,
}

/// Reads lanes such as `<parking <drive:through+right center >drive >bus 3.6`.
/// `<` marks lanes toward the reader, and `>` lanes ahead.  A number gives the
/// width of the lane before the number, in meters.
pub fn parse(text: &str) -> Result<Vec<Lane>> {
    let mut out: Vec<Lane> = Vec::new();
    for word in text.split_whitespace() {
        if let Ok(width) = word.parse() {
            out.last_mut().context("a width before any lane")?.width = width;
            continue;
        }
        let (forward, rest) = match word.split_at(1) {
            ("<", r) => (false, r),
            (">", r) => (true, r),
            _ => (true, word),
        };
        let (kind, turns) = rest.split_once(':').unwrap_or((rest, ""));
        let kind = match kind {
            "drive" => LaneKind::Drive,
            "bus" => LaneKind::Bus,
            "bike" => LaneKind::Bike,
            "parking" => LaneKind::Parking,
            "center" => LaneKind::CenterTurn,
            "express" => LaneKind::Express,
            "shoulder" => LaneKind::Shoulder,
            "median" => LaneKind::Median,
            _ => bail!("no lane kind {kind}"),
        };
        let mut lane = Lane {
            kind,
            forward,
            width: layout::usual_width(kind),
            turns: if kind == LaneKind::CenterTurn {
                TURN_LEFT
            } else {
                0
            },
        };
        for t in turns.split('+').filter(|t| !t.is_empty()) {
            let (_, bit) = TURNS
                .iter()
                .find(|x| x.0 == t)
                .with_context(|| format!("no turn {t}"))?;
            lane.turns |= bit;
        }
        out.push(lane);
    }
    ensure!(!out.is_empty(), "no lanes");
    // An island on a one-way street must not make the street two-way.
    if out.iter().all(|l| !l.forward || l.kind == LaneKind::Median) {
        out.iter_mut().for_each(|l| l.forward = false);
    }
    Ok(out)
}

/// Writes lanes the way `parse` reads them.
pub fn spell(lanes: &[Lane]) -> String {
    let word = |l: &Lane| {
        let kind = match l.kind {
            LaneKind::Drive => "drive",
            LaneKind::Bus => "bus",
            LaneKind::Bike => "bike",
            LaneKind::Parking => "parking",
            LaneKind::CenterTurn => "center",
            LaneKind::Express => "express",
            LaneKind::Shoulder => "shoulder",
            LaneKind::Median => "median",
        };
        let turns: Vec<&str> = TURNS
            .iter()
            .filter(|(_, bit)| l.kind != LaneKind::CenterTurn && l.turns & bit != 0)
            .map(|t| t.0)
            .collect();
        let way = match l.kind {
            LaneKind::CenterTurn | LaneKind::Median => "",
            _ if l.forward => ">",
            _ => "<",
        };
        let colon = if turns.is_empty() { "" } else { ":" };
        format!("{way}{kind}{colon}{} {:.1}", turns.join("+"), l.width)
    };
    lanes.iter().map(word).collect::<Vec<_>>().join(" ")
}

const TURNS: [(&str, u8); 7] = [
    ("left", TURN_LEFT),
    ("through", TURN_THROUGH),
    ("right", TURN_RIGHT),
    ("uturn", TURN_UTURN),
    ("green", GREEN),
    ("red", RED),
    ("angled", ANGLED),
];

fn entries() -> Result<Vec<Entry>> {
    let surveyed = SURVEYED.lines().skip(1).map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        ensure!(c.len() >= 6, "short line {l}");
        Ok(Entry {
            street: c[0].to_owned(),
            from: [c[1].parse()?, c[2].parse()?],
            to: [c[3].parse()?, c[4].parse()?],
            lanes: c[5].to_owned(),
            rebuilt: false,
        })
    });
    let mut all: Vec<Entry> = surveyed
        .collect::<Result<_>>()
        .context("lanes-surveyed.tsv")?;
    // Reviewed entries replace what the survey says.
    let reviewed: File = toml::from_str(REVIEWED).context("lane-corrections.toml")?;
    all.extend(reviewed.lanes);
    Ok(all)
}

/// Finds an edge of a street at a point, by the direction of travel: edge,
/// whether the edge runs along, and the meters along the edge.
struct Finder {
    index: geom::SegIndex,
}

impl Finder {
    fn new(roads: &Roads) -> Self {
        Self {
            index: geom::index(
                roads
                    .edges
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.attr.class.drivable())
                    .map(|(i, e)| (i as u32, &e.pts[..])),
            ),
        }
    }

    /// `renewed` maps an edge to the edges split from its end.
    fn at(
        &self,
        roads: &Roads,
        renewed: &HashMap<u32, Vec<u32>>,
        p: DVec2,
        along: DVec2,
        street: &str,
    ) -> Option<(u32, bool, f64)> {
        let mut ids: Vec<u32> = self
            .index
            .locate(geom::around(p, 12.0))
            .map(|s| s.id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut k = 0;
        while let Some(&i) = ids.get(k) {
            ids.extend(renewed.get(&i).into_iter().flatten());
            k += 1;
        }
        ids.into_iter()
            .filter_map(|i| {
                let e = &roads.edges[i as usize];
                let name = e.attr.name.map_or("", |n| &roads.names[n as usize]);
                if name != street {
                    return None;
                }
                let cum = geom::cumulative(&e.pts);
                let (d, s, dir) = e
                    .pts
                    .windows(2)
                    .zip(&cum)
                    .map(|(w, c)| {
                        let (d, t) = geom::seg_dist(p, w[0], w[1]);
                        let v = w[1] - w[0];
                        (d, c + t * v.length(), v.normalize_or_zero())
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))?;
                let one_way = e.attr.lanes.iter().all(|l| l.forward);
                let turn = dir.dot(along);
                if d > 12.0 || turn.abs() < 0.5 || one_way && turn < 0.0 {
                    return None;
                }
                Some((d, (i, turn > 0.0, s)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }
}

pub fn reversed(lanes: &[Lane]) -> Vec<Lane> {
    let turned = |l: &Lane| Lane {
        // A center lane has no direction.
        forward: l.kind == LaneKind::CenterTurn || !l.forward,
        ..*l
    };
    lanes.iter().rev().map(turned).collect()
}

/// Identifies the corrections and the pavement.
pub fn fingerprint(data: &Path) -> Result<String> {
    let text = [
        REVIEWED,
        SURVEYED,
        shoulders::STRETCHES,
        paving::REVIEWED,
        build::REALIGNED,
    ]
    .map(|t| {
        let mut h = std::hash::DefaultHasher::new();
        t.hash(&mut h);
        h.finish()
    });
    Ok(format!("{text:x?} {}", pavement::key(data)?))
}

/// Where the lanes of an edge come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Map,
    Measured,
    /// Measured after the outlines of the pavement were drawn.
    Rebuilt,
}

/// Applies the corrections, and returns the origin of each edge's lanes.
pub fn correct(roads: &mut Roads) -> Result<Vec<Origin>> {
    let all = entries()?;
    let finder = Finder::new(roads);
    let mut renewed: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut done = vec![Origin::Map; roads.edges.len()];
    let (mut used, mut lost) = (0, 0);
    for x in &all {
        let mut lanes = parse(&x.lanes).with_context(|| format!("{} at {:?}", x.street, x.from))?;
        let [mut a, mut b] = [x.from, x.to].map(|p| geo::project(p[0], p[1]));
        if lanes.iter().all(|l| !l.forward) {
            lanes = reversed(&lanes);
            (a, b) = (b, a);
        }
        let along = (b - a).normalize_or_zero();
        let find = |roads: &Roads, renewed: &HashMap<u32, Vec<u32>>, p| {
            finder.at(roads, renewed, p, along, &x.street)
        };
        let before = roads.edges.len();
        let chain = cover(roads, &mut renewed, find, a, b);
        // Splitting an edge keeps the lanes of both parts.
        done.resize(roads.edges.len(), Origin::Map);
        let mut parts: Vec<(u32, u32)> = renewed
            .iter()
            .flat_map(|(&i, new)| new.iter().map(move |&j| (j, i)))
            .filter(|p| p.0 as usize >= before)
            .collect();
        parts.sort_unstable();
        for (j, i) in parts {
            done[j as usize] = done[i as usize];
        }
        let Some(chain) = chain else {
            lost += 1;
            warn!("no {} from {:?} to {:?}", x.street, x.from, x.to);
            continue;
        };
        for (e, ahead) in chain {
            let attr = &mut roads.edges[e as usize].attr;
            attr.lanes = if ahead {
                lanes.clone()
            } else {
                reversed(&lanes)
            };
            done[e as usize] = if x.rebuilt {
                Origin::Rebuilt
            } else {
                Origin::Measured
            };
        }
        used += 1;
    }
    info!("lane corrections: {used} applied, and {lost} without a street");
    Ok(done)
}

/// Edges from `a` to `b`, split where a correction starts or ends midway.
fn cover(
    roads: &mut Roads,
    renewed: &mut HashMap<u32, Vec<u32>>,
    find: impl Fn(&Roads, &HashMap<u32, Vec<u32>>, DVec2) -> Option<(u32, bool, f64)>,
    a: DVec2,
    b: DVec2,
) -> Option<Vec<(u32, bool)>> {
    let mut cut = |roads: &mut Roads, p: DVec2, start: bool| -> Option<(u32, bool)> {
        let (e, ahead, s) = find(roads, renewed, p)?;
        let total = geom::length(&roads.edges[e as usize].pts);
        // The part to keep runs from `p` onward, or up to `p`.
        let later = start == ahead;
        let left = if later { s } else { total - s };
        if left < SNAP || total - left < SNAP {
            return Some((e, ahead));
        }
        let new = busways::split(roads, e, s);
        renewed.entry(e).or_default().push(new);
        Some((if later { new } else { e }, ahead))
    };
    let first = cut(roads, a, true)?;
    let last = cut(roads, b, false)?;
    // Splitting the end may have cut the start's edge.
    let first = match renewed.get(&first.0) {
        Some(list) if first.0 == last.0 || !list.is_empty() => find(roads, renewed, a)
            .map(|f| (f.0, f.1))
            .filter(|f| touches(roads, f.0, a, b))
            .unwrap_or(first),
        _ => first,
    };
    let limit = a.distance(b) * 1.8 + 60.0;
    let name = roads.edges[first.0 as usize].attr.name;
    let mut chain = vec![first];
    let mut run = 0.0;
    while chain[chain.len() - 1].0 != last.0 {
        let (e, ahead) = chain[chain.len() - 1];
        let edge = &roads.edges[e as usize];
        run += geom::length(&edge.pts);
        if run > limit || chain.len() > 60 {
            return None;
        }
        let node = if ahead { edge.attr.to } else { edge.attr.from };
        let dir = -crate::roads::heading_from(edge, node.0);
        let next = roads.nodes[node.ix()]
            .edges
            .iter()
            .filter(|&&j| j != e)
            .filter_map(|&j| {
                let o = &roads.edges[j as usize];
                let on = o.attr.from == node;
                let one_way = o.attr.lanes.iter().all(|l| l.forward);
                let ok = o.attr.name == name && o.attr.class.drivable() && (on || !one_way);
                let turn = crate::roads::heading_from(o, node.0).dot(dir);
                (ok && turn > 0.5).then_some((turn, (j, on)))
            })
            .max_by(|x, y| x.0.total_cmp(&y.0))?;
        chain.push(next.1);
    }
    // Where an entry begins at the end of an edge, that edge may be found first.
    if chain.len() > 1 && !beyond(roads, chain[0], a, true) {
        chain.remove(0);
    }
    if chain.len() > 1 && !beyond(roads, chain[chain.len() - 1], b, false) {
        chain.pop();
    }
    Some(chain)
}

/// Whether most of an edge lies past `p` in the direction of travel, or most of
/// the edge before `p`.
fn beyond(roads: &Roads, (e, ahead): (u32, bool), p: DVec2, past: bool) -> bool {
    let pts = &roads.edges[e as usize].pts;
    let cum = geom::cumulative(pts);
    let near = pts.windows(2).zip(&cum).map(|(w, c)| {
        let (d, t) = geom::seg_dist(p, w[0], w[1]);
        (d, c + t * w[0].distance(w[1]))
    });
    let s = near.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |x| x.1);
    let later = cum[cum.len() - 1] - s;
    if past == ahead { later > s } else { s > later }
}

/// Whether an edge lies on the way from `a` to `b`, not behind `a`.
fn touches(roads: &Roads, e: u32, a: DVec2, b: DVec2) -> bool {
    let p = &roads.edges[e as usize].pts;
    let middle = geom::point_at(p, &geom::cumulative(p), geom::length(p) / 2.0).0;
    (middle - a).dot(b - a) > 0.0
}

/// Where edge `i` lies inside an intersection, whose pavement also belongs to
/// the streets which cross: the width of the same street outside.
fn beyond_crossing(roads: &Roads, i: usize, width: impl Fn(usize) -> f64) -> Option<f64> {
    let e = &roads.edges[i].attr;
    let junction = |n: NodeIx| roads.nodes[n.ix()].junction;
    let within = |e: &RoadEdge| junction(e.from).is_some() && junction(e.from) == junction(e.to);
    if e.name.is_none() || e.link || !within(e) {
        return None;
    }
    let one_way = |e: &RoadEdge| {
        let mut lanes = e.lanes.iter().filter(|l| travel(l.kind));
        lanes
            .next()
            .is_some_and(|a| lanes.all(|b| a.forward == b.forward))
    };
    let side = |n: NodeIx| {
        let edges = roads.nodes[n.ix()].edges.iter().map(|&j| j as usize);
        let same = edges.filter(|&j| {
            let o = &roads.edges[j].attr;
            o.name == e.name && o.class.street() && !o.link && !within(o)
        });
        let same: Vec<usize> = same.collect();
        let halves = !one_way(e) && same.iter().all(|&j| one_way(&roads.edges[j].attr));
        match same[..] {
            [] => None,
            [a, b] if halves => Some(width(a) + width(b)),
            _ if halves => Some(f64::MAX),
            _ => same.into_iter().map(&width).reduce(f64::max),
        }
    };
    [e.from, e.to].into_iter().filter_map(side).reduce(f64::max)
}

/// Lanes, and the middle of the pavement along the edge.
pub type Fitted = (Vec<Lane>, Vec<(f64, f64)>);

/// The lanes of the same street next to a short piece at a corner, where both
/// have the same lanes to drive in.
fn behind(roads: &Roads, fitted: &[Option<Fitted>], i: usize) -> Option<Fitted> {
    let e = &roads.edges[i];
    let total = geom::length(&e.pts);
    if total > CORNER_PIECE {
        return None;
    }
    let through = |l: &&Lane| {
        matches!(
            l.kind,
            LaneKind::Drive | LaneKind::Bus | LaneKind::Express | LaneKind::Bike
        )
    };
    let kinds = |lanes: &[Lane]| -> Vec<(LaneKind, bool)> {
        let through = lanes.iter().filter(through);
        through.map(|l| (l.kind, l.forward)).collect()
    };
    let mine = kinds(&e.attr.lanes);
    let out = |pts: &[DVec2], end: bool| {
        let (a, b) = if end {
            (pts[pts.len() - 1], pts[pts.len() - 2])
        } else {
            (pts[0], pts[1])
        };
        (b - a).normalize_or_zero()
    };
    [(e.attr.from, false), (e.attr.to, true)]
        .into_iter()
        .flat_map(|(node, end)| {
            let near = roads.nodes[node.ix()].edges.iter();
            near.map(move |&j| (node, end, j as usize))
        })
        .filter_map(|(node, end, j)| {
            let (o, (lanes, middles)) = (&roads.edges[j], fitted[j].as_ref()?);
            // Whether the neighbor runs the same way.
            let same = end == (o.attr.from == node);
            let straight = out(&e.pts, end).dot(out(&o.pts, o.attr.to == node)) < -0.95;
            if j == i || !straight || o.attr.name != e.attr.name || o.attr.class != e.attr.class {
                return None;
            }
            let mut lanes = lanes.clone();
            if !same {
                lanes.reverse();
                lanes.iter_mut().for_each(|l| l.forward = !l.forward);
            }
            if kinds(&lanes) != mine {
                return None;
            }
            // Each lane keeps the arrows of this piece.
            let mut turns = e.attr.lanes.iter().filter(through);
            for l in lanes.iter_mut().filter(|l| through(&&**l)) {
                l.turns = turns.next()?.turns;
            }
            let middle = if o.attr.from == node {
                middles.first()
            } else {
                middles.last()
            };
            let middle = middle.map(|m| if same { m.1 } else { -m.1 });
            let middles = middle.map_or(vec![], |m| vec![(0.0, m), (total, m)]);
            Some((geom::length(&o.pts), (lanes, middles)))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, f)| f)
}

/// Fits roads between the curbs: lanes fill the pavement, and the centerline
/// moves to the middle.  Measured lanes keep their kinds, and lanes of rebuilt
/// streets stay as they are.
pub fn fit(roads: &mut Roads, shapes: &Shapes, known: &[Origin], osm: &Osm) {
    let wanted = |a: &RoadEdge| {
        (a.class.street() || a.class == RoadClass::Busway)
            && !a.tunnel
            && !busways::center_running(a)
    };
    let near = cells(
        roads
            .edges
            .iter()
            .filter(|e| wanted(&e.attr))
            .map(|e| &e.pts[..]),
    );
    let curbs = Curbs::new(shapes, &near);
    let around = ways(roads);
    let index = curbs::index(&around);
    let tracks: Vec<Vec<DVec2>> = osm
        .ways
        .iter()
        .filter(|w| matches!(w.tags.get("railway"), Some("light_rail" | "tram")))
        .map(|w| w.nodes.iter().map(|&n| osm.pos[n as usize]).collect())
        .collect();
    let rails = geom::index(tracks.iter().enumerate().map(|(i, t)| (i as u32, &t[..])));
    let rounds = roundabouts(osm);
    let parked = Parked::new();
    // `most` limits the width.  The street comes along where the lanes are a choice.
    let fit = |i: usize, most: f64| -> Option<(Fitted, Option<Street>)> {
        let a = around[i].attr;
        if !wanted(a) || known[i] == Origin::Rebuilt {
            return None;
        }
        let all = curbs::sections(&curbs, &around, &index, i);
        let typical = curbs::typical(&all)?;
        // Where only paint parts roads, the map's place for the lanes is the
        // best guess.
        if typical.shared && shouldered(a) {
            let v = curbs::verge(&curbs, &around, &index, i)?;
            let (lanes, middle) = shoulders(a, &v)?;
            let total = geom::length(around[i].pts);
            return Some(((lanes, vec![(0.0, middle), (total, middle)]), None));
        }
        let steady = |s: &curbs::Section| (s.width() - typical.width()).abs() < 1.5;
        let agree = all.iter().filter(|s| steady(&s.1)).count();
        if all.len() < 2 || agree * 5 < all.len() * 3 {
            return None;
        }
        // Tracks in the pavement take up room beside the lanes.
        let (p, d) = geom::point_at(
            around[i].pts,
            &geom::cumulative(around[i].pts),
            all[all.len() / 2].0,
        );
        let side = geom::left(d);
        let (u, v) = (p + side * typical.left, p + side * typical.right);
        let crossed = rails
            .locate(rstar::AABB::from_corners(
                u.min(v).to_array(),
                u.max(v).to_array(),
            ))
            .any(|s| {
                (s.b - s.a).normalize_or_zero().dot(d).abs() > 0.9
                    && geom::seg_cross(u, v, s.a, s.b).is_some()
            });
        if crossed {
            return None;
        }
        let width = typical.width().min(most);
        let sum: f64 = a.lanes.iter().map(|l| f64::from(l.width)).sum();
        // The survey measured up to the line between the halves of a street.
        let split = known[i] == Origin::Measured && typical.split;
        // Where roads share the pavement, the line between them is a guess.
        if !split && typical.shared && (a.class == RoadClass::Motorway || width < sum - 0.5) {
            return None;
        }
        let mut chosen = None;
        let lanes = if a.class == RoadClass::Busway {
            let ratio = width / sum;
            (0.75..1.7)
                .contains(&ratio)
                .then(|| scaled(&a.lanes, ratio))?
        } else if split {
            a.lanes.clone()
        } else if known[i] == Origin::Measured {
            // The survey measured these, so only a little is left to fit.
            let ratio = width / sum;
            (0.8..1.25)
                .contains(&ratio)
                .then(|| scaled(&a.lanes, ratio))?
        } else {
            let mut street = Street::of(a);
            street.shared = typical.shared;
            street.parks &=
                !rounds.contains(&roads.edges[i].way) && !curbs::parted(&around, &index, i);
            let seen = parked.at(p, d);
            street.fuller = seen.filter(|s| s[0] != s[1]).map(|s| s[1] > s[0]);
            // Leftover width of a main street is seldom a place to park.
            if a.class <= RoadClass::Tertiary {
                let least = PARKED[usize::from(a.class < RoadClass::Tertiary)];
                street.adds = seen.map_or([false; 2], |s| s.map(|full| full >= least));
            }
            chosen = Some(street);
            layout::choose(&a.lanes, width, street, None)?.0.lanes
        };
        let steady: Vec<(f64, f64)> = all
            .iter()
            .filter(|s| steady(&s.1))
            .map(|(s, x)| {
                let left = if split { x.right + sum } else { x.left };
                (*s, ((left + x.right) / 2.0).clamp(-MOST, MOST))
            })
            .collect();
        let open = width < typical.width();
        let middles = if open { vec![] } else { smoothed(&steady) };
        Some(((lanes, middles), chosen))
    };
    let (mut fitted, mut streets): (Vec<Option<Fitted>>, Vec<Option<Street>>) = (0..around.len())
        .into_par_iter()
        .map(|i| fit(i, f64::MAX).unzip())
        .map(|(f, s)| (f, s.flatten()))
        .unzip();
    let mouths: Vec<_> = (0..around.len())
        .into_par_iter()
        .filter_map(|i| {
            let width = |j: usize| {
                let lanes = fitted[j].as_ref().map_or(&around[j].attr.lanes, |f| &f.0);
                lanes.iter().map(|l| f64::from(l.width)).sum::<f64>()
            };
            fitted[i].as_ref()?;
            let (mine, most) = (width(i), beyond_crossing(roads, i, width)?);
            (mine > most + 1.5).then(|| (i, fit(i, most)))
        })
        .collect();
    for (i, f) in mouths {
        let (f, street) = f.unzip();
        (fitted[i], streets[i]) = (f, street.flatten());
    }
    blocks::agree(roads, &mut fitted, &streets);
    // Bridges hide the pavement below, so roads there take after their neighbors.
    let hidden: Vec<(usize, Fitted)> = (0..around.len())
        .filter(|&i| {
            let a = around[i].attr;
            fitted[i].is_none() && known[i] != Origin::Rebuilt && wanted(a) && shouldered(a)
        })
        .filter_map(|i| {
            let a = around[i].attr;
            let ends = [a.from, a.to].map(|n| &roads.nodes[n.ix()].edges);
            let j = ends.into_iter().flatten().map(|&j| j as usize).find(|&j| {
                let b = around[j].attr;
                b.name == a.name
                    && b.class == a.class
                    && fitted[j].is_some()
                    && b.lanes
                        .iter()
                        .map(|l| l.kind)
                        .eq(a.lanes.iter().map(|l| l.kind))
            })?;
            let (lanes, middles) = fitted[j].clone()?;
            let total = geom::length(around[i].pts);
            let turns = a.lanes.iter().map(|l| l.turns);
            let lanes = if lanes.len() == a.lanes.len() {
                let with = |(l, turns)| Lane { turns, ..l };
                lanes.into_iter().zip(turns).map(with).collect()
            } else {
                lanes
            };
            let middle = middles.first()?.1;
            Some((i, (lanes, vec![(0.0, middle), (total, middle)])))
        })
        .collect();
    for (i, f) in hidden {
        fitted[i] = Some(f);
    }
    // A bend with one lane, e.g., beside an island at a corner, is as wide as its
    // narrowest place, since long vehicles need all of the pavement there.
    let bends: Vec<(usize, Fitted)> = (0..around.len())
        .into_par_iter()
        .filter(|&i| {
            fitted[i].is_none() && known[i] == Origin::Map && !rounds.contains(&roads.edges[i].way)
        })
        .filter_map(|i| {
            let (a, pts) = (around[i].attr, around[i].pts);
            let [lane] = a.lanes[..] else {
                return None;
            };
            let street = a.class.street() || a.class == RoadClass::Service;
            let n = pts.len();
            let (into, out) = (pts[1] - pts[0], pts[n - 1] - pts[n - 2]);
            let turn = into.normalize_or_zero().dot(out.normalize_or_zero());
            if !street || a.tunnel || turn > BEND || geom::length(pts) > 70.0 {
                return None;
            }
            let mut all = curbs::sections(&curbs, &around, &index, i);
            all.retain(|s| !s.1.shared);
            let width = all.iter().map(|s| s.1.width()).reduce(f64::min)?;
            if all.len() < 2 || width < f64::from(lane.width) + 0.5 {
                return None;
            }
            let middles: Vec<(f64, f64)> = all
                .iter()
                .map(|(s, x)| (*s, ((x.left + x.right) / 2.0).clamp(-MOST, MOST)))
                .collect();
            let width = width.min(WIDEST) as f32;
            Some((i, (vec![Lane { width, ..lane }], smoothed(&middles))))
        })
        .collect();
    for (i, f) in bends {
        fitted[i] = Some(f);
    }
    // Curbs flare too close to a corner to measure the lanes there, so a street
    // keeps the lanes which it has behind.
    let corners: Vec<(usize, Fitted)> = (0..around.len())
        .into_par_iter()
        .filter(|&i| fitted[i].is_none() && known[i] == Origin::Map && wanted(around[i].attr))
        .filter_map(|i| {
            let f = behind(roads, &fitted, i)?;
            let width: f64 = f.0.iter().map(|l| f64::from(l.width)).sum();
            // The curb steps out here.
            let narrow = curbs::sections(&curbs, &around, &index, i)
                .iter()
                .any(|(_, s)| s.width() < width - 1.0);
            (!narrow).then_some((i, f))
        })
        .collect();
    for (i, f) in corners {
        fitted[i] = Some(f);
    }
    let streets: Vec<usize> = (0..around.len())
        .filter(|&i| around[i].attr.class.street() || around[i].attr.class == RoadClass::Busway)
        .collect();
    let overlap = |ways: &[Way]| -> Vec<(f64, Vec<u32>)> {
        let index = curbs::index(ways);
        streets
            .par_iter()
            .map(|&i| curbs::overlap(ways, &index, i, |_, _| true))
            .collect()
    };
    // Overlap to put up with, in meters.
    let limits: Vec<f64> = overlap(&around)
        .into_iter()
        .zip(&streets)
        .map(|(before, &i)| before.0 + (geom::length(around[i].pts) * 0.03).max(6.0))
        .collect();
    drop(around);
    let old: Vec<(Vec<Lane>, Vec<DVec2>)> = roads
        .edges
        .iter()
        .map(|e| (e.attr.lanes.clone(), e.pts.clone()))
        .collect();
    let places: Vec<DVec2> = roads.nodes.iter().map(|n| n.p).collect();
    let mut undone = 0;
    for round in 0.. {
        let middles: Vec<Vec<(f64, f64)>> = fitted
            .iter()
            .map(|f| f.as_ref().map_or(vec![], |f| f.1.clone()))
            .collect();
        for (e, f) in roads.edges.iter_mut().zip(&fitted) {
            if let Some((lanes, _)) = f {
                e.attr.lanes.clone_from(lanes);
            }
        }
        slide(roads, &middles);
        if round == ROUNDS {
            break;
        }
        // Where the fit pushes roads into each other, both return to the map.
        let worse: HashSet<usize> = overlap(&ways(roads))
            .into_iter()
            .zip(&limits)
            .zip(&streets)
            .filter(|((after, limit), _)| after.0 > **limit)
            .flat_map(|((after, _), &i)| after.1.into_iter().map(|o| o as usize).chain([i]))
            .flat_map(|i| {
                // A road left alone still moves with the ends of its neighbors.
                let e = &roads.edges[i].attr;
                let ends = [e.from, e.to].map(|n| &roads.nodes[n.ix()].edges);
                let around = ends.into_iter().flatten().map(|&j| j as usize);
                let around = around.filter(|_| fitted[i].is_none());
                [i].into_iter().chain(around).collect::<Vec<_>>()
            })
            .filter(|&i| fitted[i].is_some())
            .collect();
        if worse.is_empty() {
            break;
        }
        undone += worse.len();
        for i in worse {
            fitted[i] = None;
        }
        for (e, (lanes, pts)) in roads.edges.iter_mut().zip(&old) {
            e.attr.lanes.clone_from(lanes);
            e.pts.clone_from(pts);
        }
        for (n, p) in roads.nodes.iter_mut().zip(&places) {
            n.p = *p;
        }
    }
    let n = fitted.iter().flatten().count();
    info!("{n} roads fitted between their curbs, and {undone} left alone to avoid overlaps");
}

/// Widens the right shoulders of roads to at least the given meters.
pub fn widen(roads: &mut Roads, wide: &[(EdgeIx, f32)]) {
    let mut middles = vec![vec![]; roads.edges.len()];
    for &(e, width) in wide {
        let edge = &mut roads.edges[e.ix()];
        let lanes = &mut edge.attr.lanes;
        if lanes.last().is_none_or(|l| l.kind != LaneKind::Shoulder) {
            lanes.push(Lane {
                kind: LaneKind::Shoulder,
                forward: true,
                width: 0.0,
                turns: 0,
            });
        }
        let last = lanes.len() - 1;
        let more = (width - lanes[last].width).max(0.0);
        lanes[last].width += more;
        middles[e.ix()] = vec![(geom::length(&edge.pts) / 2.0, -f64::from(more) / 2.0)];
    }
    slide(roads, &middles);
}

/// Whether a road is a freeway or highway in one direction, or the reversible
/// lanes of a freeway.
fn shouldered(a: &RoadEdge) -> bool {
    let ends = [a.lanes.first(), a.lanes.last()];
    a.class <= RoadClass::Trunk
        && (a.class == RoadClass::Motorway || a.lanes.iter().all(|l| l.forward))
        && ends
            .iter()
            .all(|l| l.is_some_and(|l| l.kind == LaneKind::Shoulder))
}

/// Stretches the shoulders to the edges of the pavement, and leaves the lanes
/// for traffic in place.  Returns the lanes, and the middle of the road in
/// meters left of the centerline.
fn shoulders(a: &RoadEdge, v: &curbs::Verge) -> Option<(Vec<Lane>, f64)> {
    /// Narrowest shoulder worth a lane.
    const LEAST: f64 = 0.3;
    const WIDEST: f64 = 6.0;
    /// Farthest that lanes move to stay on the pavement.
    const NUDGE: f64 = 1.5;
    let (tr, tl) = v.lanes;
    let (over_left, over_right) = (tl - v.left, v.right - tr);
    let nudge = if over_left > 0.0 {
        -over_left
    } else {
        over_right.max(0.0)
    };
    if over_left + over_right > 0.0 || nudge.abs() > NUDGE {
        return None;
    }
    let left = (v.left - tl - nudge).min(WIDEST);
    let right = (tr + nudge - v.right).min(WIDEST);
    let mut lanes = a.lanes.clone();
    let n = lanes.len();
    lanes[0].width = left as f32;
    lanes[n - 1].width = right as f32;
    let kept = |w: f64| if w < LEAST { 0.0 } else { w };
    let middle = (tl + kept(left) + tr - kept(right)) / 2.0 + nudge;
    lanes.retain(|l| l.kind != LaneKind::Shoulder || f64::from(l.width) >= LEAST);
    Some((lanes, middle))
}

pub fn roundabouts(osm: &Osm) -> HashSet<i64> {
    osm.ways
        .iter()
        .filter(|w| matches!(w.tags.get("junction"), Some("roundabout" | "circular")))
        .map(|w| w.id)
        .collect()
}

pub fn ways(roads: &Roads) -> Vec<Way<'_>> {
    roads
        .edges
        .iter()
        .map(|e| Way {
            pts: &e.pts,
            attr: &e.attr,
            ends: [e.attr.from, e.attr.to].map(|n| roads.nodes[n.ix()].junction.is_some()),
        })
        .collect()
}

fn scaled(lanes: &[Lane], by: f64) -> Vec<Lane> {
    lanes
        .iter()
        .map(|l| Lane {
            width: l.width * by as f32,
            ..*l
        })
        .collect()
}

/// Averages over about 40 m.
fn smoothed(v: &[(f64, f64)]) -> Vec<(f64, f64)> {
    v.iter()
        .map(|&(s, _)| {
            let (sum, weight) = v
                .iter()
                .map(|&(t, m)| (m, (1.0 - (t - s).abs() / 40.0).max(0.0)))
                .fold((0.0, 0.0), |a, (m, w)| (a.0 + m * w, a.1 + w));
            (s, sum / weight)
        })
        .collect()
}

/// Moves each road to the given middles, in meters left of the centerline, and
/// keeps the ends of roads together.
fn slide(roads: &mut Roads, middles: &[Vec<(f64, f64)>]) {
    let at = |i: usize, start: bool| -> Option<f64> {
        let m = &middles[i];
        (if start { m.first() } else { m.last() }).map(|x| x.1)
    };
    let end = |e: &crate::roads::Edge, start: bool| -> DVec2 {
        let p = &e.pts;
        let d = if start {
            p[1] - p[0]
        } else {
            p[p.len() - 1] - p[p.len() - 2]
        };
        geom::left(d.normalize_or(DVec2::X))
    };
    let mut moves: Vec<DVec2> = (0..roads.nodes.len())
        .into_par_iter()
        .map(|n| {
            let main = |e: u32| {
                let a = &roads.edges[e as usize].attr;
                a.speed_limit > FAST && !a.link
            };
            let mut pulls: Vec<(f64, DVec2, f64, bool)> = Vec::new();
            for &e in &roads.nodes[n].edges {
                let edge = &roads.edges[e as usize];
                let start = edge.attr.from.0 == n as u32;
                if let Some(m) = at(e as usize, start) {
                    let width = f64::from(edge.attr.width());
                    pulls.push((width, end(edge, start), m, main(e)));
                }
            }
            // Ramps follow a freeway.
            if roads.nodes[n].edges.iter().filter(|&&e| main(e)).count() == 2 {
                pulls.retain(|p| p.3);
            }
            // Where a road widens, the narrow part runs over to the wide part.
            if let [a, b] = pulls[..]
                && a.1.dot(b.1).abs() > 0.8
            {
                if a.0 > b.0 + 0.5 {
                    pulls.truncate(1);
                } else if b.0 > a.0 + 0.5 {
                    pulls.remove(0);
                }
            }
            let (mut m, mut v) = (DMat2::from_diagonal(DVec2::splat(0.03)), DVec2::ZERO);
            for (_, side, by, _) in pulls {
                m += DMat2::from_cols(side * side.x, side * side.y);
                v += side * by;
            }
            (m.inverse() * v).clamp_length_max(MOST)
        })
        .collect();
    // The ends of a short road move together, or the road would turn.
    let ties: Vec<(usize, usize, f64)> = roads
        .edges
        .iter()
        .map(|e| {
            let skew = if e.attr.speed_limit > FAST {
                SKEW / 4.0
            } else {
                SKEW
            };
            (e, (e.pts[e.pts.len() - 1] - e.pts[0]).length() * skew)
        })
        .filter(|(_, apart)| *apart < 2.0 * MOST)
        .map(|(e, apart)| (e.attr.from.ix(), e.attr.to.ix(), apart))
        .collect();
    for _ in 0..30 {
        for &(a, b, apart) in &ties {
            let d = moves[a] - moves[b];
            let over = d.length() - apart;
            if over > 0.01 {
                let by = d.normalize() * over / 2.0;
                moves[a] -= by;
                moves[b] += by;
            }
        }
    }
    let nodes = &roads.nodes;
    roads.edges.par_iter_mut().enumerate().for_each(|(i, e)| {
        let (a, b) = (moves[e.attr.from.ix()], moves[e.attr.to.ix()]);
        let m = &middles[i];
        if m.is_empty() && a == DVec2::ZERO && b == DVec2::ZERO {
            return;
        }
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        // Meters over which the road leaves the node's position, as its lanes
        // move back to meet a wider road.
        let reach = |n: NodeIx, by: DVec2, start: bool| {
            let own = if start { m.first() } else { m.last() };
            let own = own.map_or(DVec2::ZERO, |y| end(e, start) * y.1);
            if nodes[n.ix()].junction.is_some() && e.attr.speed_limit <= FAST {
                15.0_f64.min(total * 0.5)
            } else {
                taper(by.distance(own), &e.attr, total)
            }
        };
        let ra = reach(e.attr.from, a, true);
        let rb = reach(e.attr.to, b, false);
        let (xs, ys): (Vec<f64>, Vec<f64>) = m.iter().copied().unzip();
        let n = (total / 4.0).ceil().max(1.0) as usize;
        let fade = |d: f64, r: f64| {
            let t = (1.0 - d / r.max(0.1)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        // Keep the way's vertices, and add some for the curves.
        let mut stops: Vec<f64> = cum.clone();
        stops.extend((1..n).map(|k| total * k as f64 / n as f64));
        stops.retain(|&s| s > 0.5 && s < total - 0.5);
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|x, y| (*x - *y).abs() < 0.5);
        stops.insert(0, 0.0);
        stops.push(total);
        e.pts = stops
            .iter()
            .map(|&s| {
                let (p, d) = geom::point_at(&e.pts, &cum, s);
                if total < SHORT {
                    return p + a.lerp(b, s / total.max(1e-6));
                }
                let own = match xs.len() {
                    0 => 0.0,
                    1 => ys[0],
                    _ => geom::lerp_at(&xs, &ys, s),
                };
                let (wa, wb) = (fade(s, ra), fade(total - s, rb));
                p + geom::left(d) * own * (1.0 - wa - wb).max(0.0) + a * wa + b * wb
            })
            .collect();
    });
    for (n, d) in roads.nodes.iter_mut().zip(moves) {
        n.p += d;
    }
}

#[cfg(test)]
mod tests {
    use rtd_core::world::{Control, NodeIx, Surface};

    use super::*;

    #[test]
    fn shoulders_reach_the_curbs_around_lanes_in_place() {
        // The express lane of US 36 near Federal Boulevard.
        let edge = RoadEdge {
            class: RoadClass::Motorway,
            lanes: parse(">shoulder 1.2 >express 3.7 >shoulder 3.0").unwrap(),
            from: NodeIx(0),
            to: NodeIx(1),
            points: vec![],
            control_from: Control::None,
            control_to: Control::None,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 29.0,
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Concrete,
            lit: false,
            traced: None,
        };
        let verge = curbs::Verge {
            lanes: (-0.95, 2.75),
            left: 6.25,
            right: -1.55,
        };
        let (lanes, middle) = shoulders(&edge, &verge).unwrap();
        let widths: Vec<f32> = lanes.iter().map(|l| (l.width * 10.0).round()).collect();
        assert_eq!(widths, [35.0, 37.0, 6.0]);
        assert!((middle - 2.35).abs() < 0.01);
    }

    #[test]
    fn lanes_parse_and_turn_around() {
        let l = parse("<parking 2.2 <drive:through+right center >drive >bus").unwrap();
        assert_eq!(l.len(), 5);
        assert_eq!((l[0].kind, l[0].width), (LaneKind::Parking, 2.2));
        assert_eq!(l[1].turns, TURN_THROUGH | TURN_RIGHT);
        let r = reversed(&l);
        assert_eq!((r[0].kind, r[0].forward), (LaneKind::Bus, false));
        assert!(r[2].forward && r[4].forward);
        assert_eq!(spell(&parse(&spell(&r)).unwrap()), spell(&r));
        assert!(parse("<tram").is_err());
    }

    #[test]
    fn every_entry_parses() {
        for x in entries().unwrap() {
            parse(&x.lanes).unwrap();
        }
    }
}
