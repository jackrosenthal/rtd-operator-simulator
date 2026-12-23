//! Finds the places of written turns by the names of the streets.

use std::collections::VecDeque;

use glam::{DVec2, DVec3};
use rtd_core::world::{EdgeIx, Lane, LaneKind, NodeIx, RoadClass, RoadEdge, RoadGraph};
use rtd_schedule::directions::{Way, WrittenTurn};

/// Meters before an intersection.  A point inside could lie on the street
/// beyond.
const BEFORE: f64 = 18.0;
/// Longest ramp, in meters.
const RAMP: f64 = 1_800.0;
/// Extra meters for leaving out a turn.
const SKIP: f64 = 3_000.0;
/// Two places are the same intersection within this distance.
const SAME: f64 = 120.0;
/// A place is certain when every other one takes this much longer.
const CERTAIN: f64 = 300.0;

#[derive(Clone, Debug, PartialEq)]
struct Road {
    /// Name without direction and type, or the number of a highway.
    core: String,
    /// E.g., `ave`.
    kind: Option<&'static str>,
}

impl Road {
    fn is(&self, other: &Road) -> bool {
        self.core == other.core
            && (self.kind == other.kind || self.kind.is_none() || other.kind.is_none())
    }
}

/// What a written turn leads onto.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    road: Road,
    /// Direction of travel, for highways.
    toward: Option<DVec2>,
}

/// Where the bus passes, and the direction there.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: DVec2,
    heading: f64,
}

const KINDS: [(&str, &str); 22] = [
    ("street", "st"),
    ("st", "st"),
    ("avenue", "ave"),
    ("ave", "ave"),
    ("boulevard", "blvd"),
    ("blvd", "blvd"),
    ("drive", "dr"),
    ("dr", "dr"),
    ("road", "rd"),
    ("rd", "rd"),
    ("parkway", "pkwy"),
    ("pkwy", "pkwy"),
    ("court", "ct"),
    ("ct", "ct"),
    ("circle", "cir"),
    ("cir", "cir"),
    ("place", "pl"),
    ("pl", "pl"),
    ("lane", "ln"),
    ("ln", "ln"),
    ("way", "way"),
    ("freeway", "fwy"),
];

/// `I-70`, `US36`, and `C-470` as in the map's numbers, e.g., `i70`.
fn highway(word: &str) -> Option<String> {
    let split = word.find(|c: char| c.is_ascii_digit())?;
    let (system, number) = word.split_at(split);
    let system = match system.trim_end_matches(['-', ' ']) {
        "i" => "i",
        "us" => "us",
        "c" | "co" | "sh" => "co",
        "e" => "e",
        _ => return None,
    };
    let number: String = number.chars().take_while(char::is_ascii_digit).collect();
    Some(format!("{system}{number}"))
}

fn road(text: &str) -> Option<Road> {
    let text = text.to_lowercase();
    let mut words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    let number = match words[..] {
        [system @ ("i" | "us" | "co" | "sh"), number, ..] => highway(&format!("{system}{number}")),
        [word, ..] => highway(word),
        [] => None,
    };
    if let Some(core) = number {
        return Some(Road { core, kind: None });
    }
    let compass = ["n", "s", "e", "w", "north", "south", "east", "west"];
    if words.len() > 1 && compass.contains(&words[0]) {
        words.remove(0);
    }
    if words.len() > 1 && compass.contains(&words[words.len() - 1]) {
        words.pop();
    }
    let mut kind = None;
    while words.len() > 1
        && let Some(k) = KINDS.iter().find(|k| k.0 == words[words.len() - 1])
    {
        kind = Some(k.1);
        words.pop();
    }
    (!words.is_empty()).then(|| Road {
        core: words.join(" "),
        kind,
    })
}

/// Reads, e.g., `To I-25 (Sb)`, `Exit & (L) - Hampden Ave`, and `(R) Main St`.
fn target(text: &str) -> Option<Target> {
    let mut rest = text.trim();
    if let Some(exit) = rest.strip_prefix("Exit") {
        rest = [" - ", " to ", ") "]
            .iter()
            .find_map(|m| exit.split_once(m))
            .map_or(exit, |s| s.1);
        rest = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
    }
    for mark in ["(R)", "(L)", "(C)", "To ", "to "] {
        rest = rest.trim().strip_prefix(mark).unwrap_or(rest);
    }
    let toward = [
        ("(Nb)", DVec2::Y),
        ("(Sb)", DVec2::NEG_Y),
        ("(Eb)", DVec2::X),
        ("(Wb)", DVec2::NEG_X),
    ]
    .into_iter()
    .find(|t| rest.contains(t.0));
    let name = rest.split('(').next().unwrap_or(rest);
    Some(Target {
        road: road(name)?,
        toward: toward.map(|t| t.1),
    })
}

struct Names<'a> {
    roads: &'a RoadGraph,
    /// For every name and number of the map.
    known: Vec<Vec<Road>>,
}

impl<'a> Names<'a> {
    fn new(roads: &'a RoadGraph) -> Self {
        let known = roads
            .names
            .iter()
            .map(|n| n.split(';').filter_map(road).collect());
        Self {
            known: known.collect(),
            roads,
        }
    }

    fn edge(&self, e: EdgeIx) -> &'a RoadEdge {
        &self.roads.edges[e.ix()]
    }

    fn is(&self, e: EdgeIx, road: &Road) -> bool {
        let e = self.edge(e);
        e.class <= RoadClass::Residential
            && [e.name, e.ref_]
                .into_iter()
                .flatten()
                .any(|n| self.known[n as usize].iter().any(|r| r.is(road)))
    }

    fn at(&self, n: NodeIx) -> DVec2 {
        let p = self.roads.nodes[n.ix()].pos;
        DVec2::new(p[0].into(), p[1].into())
    }

    /// Direction along an edge away from one of the ends.
    fn away(&self, e: EdgeIx, from: NodeIx) -> DVec2 {
        let edge = self.edge(e);
        let p = |i: usize| DVec2::new(edge.points[i][0].into(), edge.points[i][1].into());
        let n = edge.points.len();
        let d = if edge.from == from {
            p(1) - p(0)
        } else {
            p(n - 2) - p(n - 1)
        };
        d.normalize_or(DVec2::X)
    }

    /// Whether traffic may leave `from` along the edge.
    fn leaves(&self, e: EdgeIx, from: NodeIx) -> bool {
        let edge = self.edge(e);
        let forward = edge.from == from;
        edge.lanes.iter().any(|l| drives(l) && l.forward == forward)
    }

    /// Whether traffic may come to `to` along the edge.
    fn comes(&self, e: EdgeIx, to: NodeIx) -> bool {
        let edge = self.edge(e);
        let forward = edge.to == to;
        edge.lanes.iter().any(|l| drives(l) && l.forward == forward)
    }

    /// Every place where a turn from one road onto another is possible.
    fn spots(&self, from: &Road, to: &Target, way: Option<Way>) -> Vec<Spot> {
        let mut out = Vec::new();
        let named: Vec<bool> = self
            .known
            .iter()
            .map(|k| k.iter().any(|r| r.is(from)))
            .collect();
        for (i, node) in self.roads.nodes.iter().enumerate() {
            let n = NodeIx(i as u32);
            let near = node.edges.iter().any(|&e| {
                let e = self.edge(e);
                [e.name, e.ref_]
                    .into_iter()
                    .flatten()
                    .any(|n| named[n as usize])
            });
            if !near {
                continue;
            }
            for &a in node
                .edges
                .iter()
                .filter(|&&e| self.is(e, from) && self.comes(e, n))
            {
                let before = -self.away(a, n);
                for &b in node.edges.iter().filter(|&&e| e != a && self.leaves(e, n)) {
                    let after = self.away(b, n);
                    if self.edge(b).link && !self.edge(a).link {
                        if self.leads(b, n, to) {
                            out.push(self.middle(b, n));
                        }
                    } else if self.is(b, &to.road)
                        && fits(before.perp_dot(after).atan2(before.dot(after)), way)
                        && to.toward.is_none_or(|t| t.dot(after) > -0.3)
                    {
                        out.push(Spot {
                            at: self.at(n) - before * BEFORE,
                            heading: before.to_angle(),
                        });
                    }
                }
            }
        }
        out
    }

    fn other(&self, e: EdgeIx, n: NodeIx) -> NodeIx {
        let edge = self.edge(e);
        if edge.from == n { edge.to } else { edge.from }
    }

    fn length(&self, e: EdgeIx) -> f64 {
        let p = |q: &[f32; 3]| DVec2::new(q[0].into(), q[1].into());
        self.edge(e)
            .points
            .windows(2)
            .map(|w| p(&w[0]).distance(p(&w[1])))
            .sum()
    }

    /// Whether the ramp which leaves `n` along `e` comes to the target.
    fn leads(&self, e: EdgeIx, n: NodeIx, to: &Target) -> bool {
        let mut open = VecDeque::from([(self.other(e, n), self.length(e))]);
        let mut seen = vec![n, self.other(e, n)];
        while let Some((n, so_far)) = open.pop_front() {
            for &e in &self.roads.nodes[n.ix()].edges {
                if !self.leaves(e, n) {
                    continue;
                }
                let after = self.away(e, n);
                if !self.edge(e).link
                    && self.is(e, &to.road)
                    && to.toward.is_none_or(|t| t.dot(after) > -0.1)
                {
                    return true;
                }
                let next = self.other(e, n);
                let far = so_far + self.length(e);
                if self.edge(e).link && far < RAMP && !seen.contains(&next) {
                    seen.push(next);
                    open.push_back((next, far));
                }
            }
        }
        false
    }

    fn middle(&self, e: EdgeIx, from: NodeIx) -> Spot {
        let edge = self.edge(e);
        let p = |i: usize| DVec2::new(edge.points[i][0].into(), edge.points[i][1].into());
        let i = edge.points.len() / 2;
        let (a, b) = if edge.from == from {
            (i - 1, i)
        } else {
            (i, i - 1)
        };
        Spot {
            at: (p(a) + p(b)) / 2.0,
            heading: (p(b) - p(a)).to_angle(),
        }
    }
}

fn drives(l: &Lane) -> bool {
    matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Whether an angle to the left agrees with the written turn.
fn fits(angle: f64, way: Option<Way>) -> bool {
    match way {
        Some(Way::Left) => angle > 0.35,
        Some(Way::Right) => angle < -0.35,
        Some(Way::Straight) => angle.abs() < 0.9,
        Some(Way::BearLeft) => angle > -0.2,
        Some(Way::BearRight) => angle < 0.2,
        None => true,
    }
}

/// Places of the turns on the way from one point to another, in order, with the
/// direction of travel.  Leaves out turns whose place is unknown or uncertain.
pub fn places(
    roads: &RoadGraph,
    turns: &[WrittenTurn],
    from: DVec2,
    to: DVec2,
) -> Vec<(DVec2, f64)> {
    let names = Names::new(roads);
    let mut on: Option<Road> = None;
    let mut choices: Vec<Vec<Spot>> = Vec::new();
    for t in turns.iter().filter(|t| !t.gone && !t.alternate) {
        let next = target(&t.text);
        let known = t.place().zip(t.heading()).map(|(p, heading)| Spot {
            at: p - DVec2::from_angle(heading) * BEFORE,
            heading,
        });
        let spots = match (known, &on, &next) {
            (Some(k), ..) => vec![k],
            (None, Some(a), Some(b)) if !b.road.is(a) => names.spots(a, b, t.way()),
            _ => Vec::new(),
        };
        if !spots.is_empty() {
            choices.push(spots);
        }
        on = next
            .map(|n| n.road)
            .filter(|r| names.known.iter().flatten().any(|k| k.is(r)));
    }
    let chosen = shortest(&choices, from, to);
    let mut out = Vec::new();
    for (i, spot) in chosen.iter().enumerate() {
        let Some(spot) = spot else { continue };
        let before = chosen[..i]
            .iter()
            .flatten()
            .next_back()
            .map_or(from, |s| s.at);
        let after = chosen[i + 1..].iter().flatten().next().map_or(to, |s| s.at);
        let detour = |s: &Spot| before.distance(s.at) + s.at.distance(after);
        let certain = choices[i]
            .iter()
            .filter(|s| s.at.distance(spot.at) > SAME)
            .all(|s| detour(s) > detour(spot) + CERTAIN);
        if certain {
            out.push((spot.at, spot.heading));
        }
    }
    out
}

/// Cost up to a spot, and the spot before, as turn and index.
type Step = (f64, Option<(usize, usize)>);

/// One spot of every turn, or `None`, so that the way through them is short.
fn shortest(choices: &[Vec<Spot>], from: DVec2, to: DVec2) -> Vec<Option<Spot>> {
    let mut cost: Vec<Vec<Step>> = Vec::new();
    let best = |cost: &[Vec<Step>], at: DVec2, turn: usize| {
        let mut best = (from.distance(at) + SKIP * turn as f64, None);
        for (t, row) in cost.iter().enumerate() {
            for (k, c) in row.iter().enumerate() {
                let skipped = SKIP * (turn - t - 1) as f64;
                let c = c.0 + choices[t][k].at.distance(at) + skipped;
                if c < best.0 {
                    best = (c, Some((t, k)));
                }
            }
        }
        best
    };
    for (t, spots) in choices.iter().enumerate() {
        let row = spots.iter().map(|s| best(&cost, s.at, t)).collect();
        cost.push(row);
    }
    let mut out = vec![None; choices.len()];
    let mut last = best(&cost, to, choices.len()).1;
    while let Some((t, k)) = last {
        out[t] = Some(choices[t][k]);
        last = cost[t][k].1;
    }
    out
}

/// Lifts a place to the height of the nearest street, if one is near.
pub fn lift(roads: &RoadGraph, p: DVec2) -> Option<DVec3> {
    let place = |n: &rtd_core::world::RoadNode| DVec3::from(n.pos.map(f64::from));
    roads
        .nodes
        .iter()
        .map(place)
        .min_by(|a, b| {
            let away = |n: &DVec3| n.truncate().distance_squared(p);
            away(a).total_cmp(&away(b))
        })
        .filter(|n| n.truncate().distance(p) < 60.0)
        .map(|n| p.extend(n.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_name_their_roads() {
        let read = |text: &str| {
            let t = target(text).unwrap();
            (t.road.core, t.road.kind, t.toward)
        };
        assert_eq!(
            read("To I-25 (Sb)"),
            ("i25".into(), None, Some(DVec2::NEG_Y))
        );
        assert_eq!(
            read("To US 36 (Wb)"),
            ("us36".into(), None, Some(DVec2::NEG_X))
        );
        assert_eq!(
            read("Exit & (L) - Hampden Ave"),
            ("hampden".into(), Some("ave"), None)
        );
        assert_eq!(
            read("Exit 1A & (R) to I-25 (Nb)"),
            ("i25".into(), None, Some(DVec2::Y))
        );
        assert_eq!(
            read("Exit 213 Park Ave"),
            ("park".into(), Some("ave"), None)
        );
        assert_eq!(read("(R) Delgany St"), ("delgany".into(), Some("st"), None));
    }

    #[test]
    fn streets_match_with_and_without_a_type() {
        let r = |text| road(text).unwrap();
        assert!(r("East Colfax Avenue").is(&r("Colfax")));
        assert!(r("I 25").is(&r("I-25")));
        assert!(r("Columbus Way").is(&r("Columbus")));
        assert!(!r("15th Street").is(&r("15th Ave")));
    }
}
