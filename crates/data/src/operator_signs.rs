//! Chooses posts for operator turn signs from the packed paths of buses.  RTD
//! publishes no list of the signs, so the places are inferred, except those
//! which photos show.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use glam::{DVec2, IVec2};
use rayon::prelude::*;
use rtd_core::network::{Mode, Network, Pattern};
use rtd_core::world::{Lane, LaneKind, PropKind, RoadClass, RoadEdge, RoadGraph, TURN_RIGHT, Tile};
use rtd_core::{assets, geo, pack};
use serde::Deserialize;
use tracing::info;

const FILE: &str = "assets/service/operator_signs.toml";
const MARK: &str = "# Inferred\n\n";
/// Meters from a post to the turn that a sign there announces.
const AHEAD: f64 = 200.0;
/// The same where buses cross lanes to turn left.
const LANES: f64 = 500.0;
/// Meters which buses need to cross lanes.
const CROSS: f64 = 45.0;
/// Meters before a turn where a plate is red instead of green.
const EARLY: f64 = 100.0;
/// Most names on one plate.
const LIST: usize = 9;
/// Most names in one row of a plate with several panels.
const PANEL: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Way {
    Left,
    Straight,
    Right,
}

/// One street's arrival at an intersection where buses turn.
struct Approach {
    at: DVec2,
    /// Compass degrees.
    heading: f64,
    /// Weekly trips by route and way.
    trips: BTreeMap<String, BTreeMap<Way, usize>>,
    /// Trips which turn after a last stop, by stop, with the meters between.
    stops: BTreeMap<String, (usize, f64)>,
    /// Curb on the right, by meters before the turn.
    curb: Vec<(f64, DVec2)>,
    /// The bus crosses lanes to turn left.
    wide: bool,
    /// Traffic in the right lane must turn right.
    right_only: bool,
}

/// Post other than a bus stop's.
struct Post {
    at: DVec2,
    /// Compass degrees.
    faces: f64,
    stop_sign: bool,
}

fn apart(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

fn compass(d: DVec2) -> f64 {
    d.x.atan2(d.y).to_degrees()
}

/// Name as RTD paints it on tall plates, e.g., `Dash`.
fn painted(id: &str) -> String {
    if id.len() > 3 && id.chars().all(|c| c.is_ascii_uppercase()) {
        format!("{}{}", &id[..1], id[1..].to_lowercase())
    } else {
        id.to_owned()
    }
}

/// Names of routes which go one way.  Branches share the route's name, e.g., 228
/// for 228A and FF for FF1, unless a branch goes another way.
fn names(routes: &[&String], others: &[&String]) -> Vec<String> {
    let stem = |s: &str| {
        let branch = |c: char| match s.as_bytes()[0].is_ascii_digit() {
            // An L marks a limited, which is another route.
            true => c.is_ascii_uppercase() && c != 'L',
            false => c.is_ascii_digit(),
        };
        s.trim_end_matches(branch).to_owned()
    };
    let shared = |s: &str| !others.iter().any(|r| stem(r) == stem(s));
    let mut out: Vec<String> = Vec::new();
    for r in routes {
        let name = if shared(r) { stem(r) } else { (*r).clone() };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    let number = |s: &String| -> u32 {
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().unwrap_or(u32::MAX)
    };
    out.sort_by_key(|s| (number(s), s.clone()));
    out
}

pub fn run(data: &Path) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let roads: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
    let approaches = approaches(&net, &roads);
    let (poles, posts) = posts(data)?;

    let old = assets::text(FILE.trim_start_matches("assets/")).unwrap_or_default();
    let head = old.split_once(MARK).map_or(&*old, |(head, _)| head);
    let seen: Seen = toml::from_str(head)?;
    let mut signs: BTreeMap<String, (f64, String)> = BTreeMap::new();
    let mut count = BTreeMap::new();
    for a in &approaches {
        let known = seen.sign.iter().find(|s| {
            let close = s
                .turn_at
                .is_some_and(|[lat, lon]| geo::project(lat, lon).distance(a.at) < 40.0);
            let pole = s.stop.as_ref().is_some_and(|id| a.stops.contains_key(id));
            (close || pole) && apart(s.approach, a.heading) < 40.0
        });
        let Some(ways) = Ways::new(a) else { continue };
        let place = place(a, &ways, &poles, &posts);
        if let Some(k) = known {
            info!("photo: {k:?}\n  inferred: {:?} {place:?}", ways.by);
            continue;
        }
        let Some((key, far)) = place else {
            *count.entry("without a post").or_insert(0) += 1;
            continue;
        };
        let at_stop = key.starts_with("stop");
        let taken = |k: &Photo| k.stop.as_ref().is_some_and(|id| key == stop_key(id));
        if seen.sign.iter().any(taken) {
            continue;
        }
        let Some((kind, plates)) = design(a, &ways, at_stop, far) else {
            *count.entry("too many names").or_insert(0) += 1;
            continue;
        };
        let (lat, lon) = geo::unproject(a.at);
        let mut text = format!("[[sign]]\n{key}\nturn_at = [{lat:.5}, {lon:.5}]\n");
        writeln!(text, "approach = {:.0}", a.heading.rem_euclid(360.0))?;
        text.push_str(&plates);
        // A pole holds the sign for the first of two turns.
        match signs.get(&key) {
            Some((d, _)) if *d <= far => {}
            _ => {
                signs.insert(key, (far, text));
                *count.entry(kind).or_insert(0) += 1;
            }
        }
    }
    info!("{} signs: {count:?}", signs.len());
    let body: Vec<String> = signs.into_values().map(|s| s.1).collect();
    std::fs::write(FILE, format!("{head}{MARK}{}", body.join("\n")))?;
    Ok(())
}

/// Signs which photos show.
#[derive(Default, Deserialize)]
struct Seen {
    #[serde(default)]
    sign: Vec<Photo>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Photo {
    stop: Option<String>,
    above: Option<String>,
    turn_at: Option<[f64; 2]>,
    approach: f64,
    plates: toml::Value,
}

/// Bus stops with a pole, and other posts.
fn posts(data: &Path) -> Result<(HashSet<String>, Vec<Post>)> {
    let paths: Vec<_> = std::fs::read_dir(data.join("pack/tiles"))?
        .map(|e| Ok(e?.path()))
        .collect::<Result<_>>()?;
    let tiles: Vec<Tile> = paths
        .par_iter()
        .map(|p| pack::load(p))
        .collect::<Result<_>>()?;
    let (mut poles, mut posts) = (HashSet::new(), Vec::new());
    for tile in tiles {
        for p in tile.props {
            let stop_sign = p.kind == PropKind::StopSign;
            match p.kind {
                PropKind::BusStopSign { stop } => {
                    poles.insert(stop);
                }
                PropKind::StopSign | PropKind::SpeedLimit { .. } => posts.push(Post {
                    at: DVec2::new(p.pos[0].into(), p.pos[1].into()),
                    faces: 90.0 - f64::from(p.heading).to_degrees(),
                    stop_sign,
                }),
                _ => {}
            }
        }
    }
    Ok((poles, posts))
}

/// Finds the turns of every bus, and how the buses of each route go there.
fn approaches(net: &Network, roads: &RoadGraph) -> Vec<Approach> {
    let mut runs = vec![0usize; net.patterns.len()];
    for t in &net.trips {
        runs[t.pattern.ix()] += 1;
    }
    let buses: Vec<(&Pattern, usize, Line)> = net
        .patterns
        .iter()
        .zip(&runs)
        .filter(|(p, runs)| **runs > 0 && net.routes[p.route.ix()].mode == Mode::Bus)
        .map(|(p, runs)| (p, *runs, Line::new(net, p)))
        .collect();
    let cell = |p: DVec2| (p / 40.0).floor().as_ivec2();
    let mut out: Vec<Approach> = Vec::new();
    let mut index: HashMap<IVec2, Vec<usize>> = HashMap::new();
    for (p, _, line) in &buses {
        for (s, a, b) in line.corners(net, roads, p) {
            let into = line.along(s - 45.0, s - 20.0);
            let bend = turn(into, line.along(s + 20.0, s + 45.0));
            if !(40.0..150.0).contains(&bend.abs()) || !street(a) || !street(b) {
                continue;
            }
            let (at, heading) = (line.at(s), compass(into));
            let near = index.get(&cell(at)).into_iter().flatten();
            let known = near
                .into_iter()
                .any(|&i| out[i].at.distance(at) < 30.0 && apart(out[i].heading, heading) < 40.0);
            if known {
                continue;
            }
            for x in -1..=1 {
                for y in -1..=1 {
                    let c = cell(at) + IVec2::new(x, y);
                    index.entry(c).or_default().push(out.len());
                }
            }
            out.push(Approach {
                at,
                heading,
                trips: BTreeMap::new(),
                stops: BTreeMap::new(),
                curb: Vec::new(),
                wide: false,
                right_only: false,
            });
        }
    }
    for (p, runs, line) in &buses {
        let route = &net.routes[p.route.ix()];
        // Nearest pass of each approach.
        let mut near: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for (q, s) in line.points.iter().zip(&line.dist) {
            for &i in index.get(&cell(*q)).into_iter().flatten() {
                let a = &out[i];
                let d = q.distance(a.at);
                if d < 30.0
                    && apart(compass(line.along(s - 45.0, s - 20.0)), a.heading) < 40.0
                    && near.get(&i).is_none_or(|n| d < n.0)
                {
                    near.insert(i, (d, *s));
                }
            }
        }
        for (i, (_, s)) in near {
            let a = &mut out[i];
            let way = match turn(
                line.along(s - 45.0, s - 20.0),
                line.along(s + 20.0, s + 45.0),
            ) {
                b if b.abs() < 40.0 => Way::Straight,
                b if b.abs() > 150.0 => continue,
                b if b > 0.0 => Way::Left,
                _ => Way::Right,
            };
            let trips = a.trips.entry(route.short_name.to_uppercase()).or_default();
            *trips.entry(way).or_default() += runs;
            if a.curb.is_empty() {
                a.curb = line.curb(net, roads, p, s);
            }
            if let Some((e, forward)) = line.edge(net, roads, p, s - 30.0) {
                let lanes: Vec<&Lane> = travel(e, forward).collect();
                a.wide |= way == Way::Left && lanes.len() > 1;
                let right = if forward { lanes.last() } else { lanes.first() };
                let marks = right.map_or(0, |l| l.turns & 7);
                a.right_only |= lanes.len() > 1 && marks == TURN_RIGHT;
            }
            let last = p.stops.iter().rev().find(|c| f64::from(c.dist) < s - 8.0);
            if way != Way::Straight
                && let Some(c) = last
                && s - f64::from(c.dist) < LANES
            {
                let stop = &net.stops[c.stop.ix()];
                if stop.gate.is_none() && stop.parent.is_none() {
                    let e = a.stops.entry(stop.id.clone()).or_default();
                    e.0 += runs;
                    e.1 = s - f64::from(c.dist);
                }
            }
        }
    }
    out
}

/// Counterclockwise degrees from one direction to another.
fn turn(into: DVec2, out: DVec2) -> f64 {
    into.perp_dot(out).atan2(into.dot(out)).to_degrees()
}

fn street(e: &RoadEdge) -> bool {
    e.class <= RoadClass::Residential && !e.link
}

fn travel(e: &RoadEdge, forward: bool) -> impl Iterator<Item = &Lane> {
    e.lanes
        .iter()
        .filter(move |l| l.forward == forward && matches!(l.kind, LaneKind::Drive | LaneKind::Bus))
}

/// Path with a point at least every 5 m.
struct Line {
    points: Vec<DVec2>,
    dist: Vec<f64>,
}

impl Line {
    fn new(net: &Network, p: &Pattern) -> Self {
        let shape = &net.shapes[p.shape.ix()];
        let xy = |q: &[f32; 3]| DVec2::new(q[0].into(), q[1].into());
        let mut out = Self {
            points: vec![],
            dist: vec![],
        };
        for (q, s) in shape.path.windows(2).zip(shape.dist.windows(2)) {
            let (a, b) = (xy(&q[0]), xy(&q[1]));
            let (s0, s1) = (f64::from(s[0]), f64::from(s[1]));
            let n = ((s1 - s0) / 5.0).ceil().max(1.0);
            for k in 0..n as usize {
                let t = k as f64 / n;
                out.points.push(a.lerp(b, t));
                out.dist.push(s0 + (s1 - s0) * t);
            }
        }
        out
    }

    fn at(&self, s: f64) -> DVec2 {
        let i = self.dist.partition_point(|d| *d < s);
        self.points[i.min(self.points.len() - 1)]
    }

    fn along(&self, a: f64, b: f64) -> DVec2 {
        self.at(b) - self.at(a)
    }

    fn edge<'a>(
        &self,
        net: &Network,
        roads: &'a RoadGraph,
        p: &Pattern,
        s: f64,
    ) -> Option<(&'a RoadEdge, bool)> {
        let legs = &net.shapes[p.shape.ix()].legs;
        let l = legs
            .iter()
            .find(|l| f64::from(l.start) <= s && s < f64::from(l.end))?;
        Some((&roads.edges[l.edge? as usize], l.forward))
    }

    /// Places where the street's name changes, with the streets 20 m to each
    /// side.
    fn corners<'a>(
        &self,
        net: &Network,
        roads: &'a RoadGraph,
        p: &Pattern,
    ) -> Vec<(f64, &'a RoadEdge, &'a RoadEdge)> {
        let legs = &net.shapes[p.shape.ix()].legs;
        legs.windows(2)
            .filter_map(|w| {
                let [a, b] = [w[0].edge?, w[1].edge?].map(|e| &roads.edges[e as usize]);
                (a.name != b.name).then_some(())?;
                let s = f64::from(w[1].start);
                let [a, b] = [s - 20.0, s + 20.0].map(|s| self.edge(net, roads, p, s));
                let (a, b) = (a?.0, b?.0);
                (a.name != b.name).then_some((s, a, b))
            })
            .collect()
    }

    /// Curb on the right before the turn at `s`.
    fn curb(&self, net: &Network, roads: &RoadGraph, p: &Pattern, s: f64) -> Vec<(f64, DVec2)> {
        (3..=(LANES / 10.0) as usize)
            .map(|k| k as f64 * 10.0)
            .take_while(|back| *back < s)
            .filter_map(|back| {
                let (e, forward) = self.edge(net, roads, p, s - back)?;
                let q = self.at(s - back);
                let ahead = self
                    .along(s - back - 6.0, s - back + 6.0)
                    .normalize_or_zero();
                // The path keeps to a lane, so measure from the street's line.
                let (center, _) = closest(e, q);
                let half = f64::from(e.width()) / 2.0;
                let one_way = e.lanes.iter().all(|l| l.forward == forward);
                (one_way || half > 0.0).then_some(())?;
                Some((back, center - ahead.perp() * (half + 1.2)))
            })
            .collect()
    }
}

/// Closest point on a street's line, and the distance.
fn closest(e: &RoadEdge, q: DVec2) -> (DVec2, f64) {
    let xy = |p: &[f32; 3]| DVec2::new(p[0].into(), p[1].into());
    e.points
        .windows(2)
        .map(|w| {
            let (a, b) = (xy(&w[0]), xy(&w[1]));
            let t = (q - a).dot(b - a) / (b - a).length_squared().max(1e-9);
            let c = a.lerp(b, t.clamp(0.0, 1.0));
            (c, c.distance(q))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((q, 0.0))
}

/// Routes by the way they go.
struct Ways<'a> {
    by: BTreeMap<Way, Vec<&'a String>>,
    /// Trips of one route part here.
    mixed: bool,
}

impl<'a> Ways<'a> {
    fn new(a: &'a Approach) -> Option<Self> {
        let (mut by, mut mixed) = (BTreeMap::<Way, Vec<&String>>::new(), false);
        for (route, trips) in &a.trips {
            let all: usize = trips.values().sum();
            let (way, most) = trips.iter().max_by_key(|t| *t.1)?;
            // A number says too little when trips of the route part here.
            if most * 10 < all * 9 {
                mixed = true;
            } else {
                by.entry(*way).or_default().push(route);
            }
        }
        by.keys()
            .any(|w| *w != Way::Straight)
            .then_some(Self { by, mixed })
    }

    fn part(&self) -> bool {
        self.by.len() > 1 || self.mixed
    }
}

/// Post for a sign, as TOML, and the meters from there to the turn.  Every
/// sign in the photos shares a post with another sign.
fn place(
    a: &Approach,
    ways: &Ways,
    poles: &HashSet<String>,
    posts: &[Post],
) -> Option<(String, f64)> {
    let cross = a.wide && ways.by.contains_key(&Way::Left);
    let (near, far) = if cross { (CROSS, LANES) } else { (8.0, AHEAD) };
    let faces = |p: &&Post| apart(p.faces, a.heading + 180.0) < 40.0;
    let corner = posts
        .iter()
        .filter(|p| p.stop_sign && p.at.distance(a.at) < 28.0)
        .filter(faces)
        .min_by(|x, y| x.at.distance(a.at).total_cmp(&y.at.distance(a.at)));
    let name = |at: DVec2, above: &str| {
        let (lat, lon) = geo::unproject(at);
        format!("post = [{lat:.6}, {lon:.6}]\nabove = \"{above}\"")
    };
    if let Some(p) = corner {
        return Some((name(p.at, "stop_sign"), 0.0));
    }
    let stop = a
        .stops
        .iter()
        .filter(|(id, (_, d))| poles.contains(*id) && *d < far)
        .max_by_key(|(_, (trips, _))| *trips);
    if let Some((id, (_, d))) = stop {
        return Some((stop_key(id), *d));
    }
    let limit = a
        .curb
        .iter()
        .filter(|c| (near..far).contains(&c.0))
        .find_map(|(d, c)| {
            let p = posts.iter().filter(|p| !p.stop_sign).filter(faces);
            p.min_by(|x, y| x.at.distance(*c).total_cmp(&y.at.distance(*c)))
                .filter(|p| p.at.distance(*c) < 9.0)
                .map(|p| (name(p.at, "speed_limit"), *d))
        });
    if limit.is_some() {
        return limit;
    }
    let lane = a.curb.iter().find(|c| c.0 >= near.max(40.0))?;
    a.right_only.then(|| (name(lane.1, "right_lane"), lane.0))
}

fn stop_key(id: &str) -> String {
    format!("stop = \"{id}\"")
}

/// Kind of a sign, and the plates as TOML.  The photos show the layouts.
fn design(a: &Approach, ways: &Ways, at_stop: bool, far: f64) -> Option<(&'static str, String)> {
    let list = |w: Way| {
        let others: Vec<&String> = ways
            .by
            .iter()
            .filter(|(o, _)| **o != w)
            .flat_map(|(_, r)| r.iter().copied())
            .collect();
        ways.by.get(&w).map(|r| names(r, &others))
    };
    let word = |w: Way| match w {
        Way::Left => "left",
        Way::Straight => "straight",
        Way::Right => "right",
    };
    let panel = |w: Way, text: &[String], layout: &str| {
        let layout = match layout {
            "" => String::new(),
            l => format!(", layout = \"{l}\""),
        };
        format!("{{ turn = \"{}\", text = {text:?}{layout} }}", word(w))
    };
    let plates = |rows: &[String]| match rows {
        [one] => format!("plates = [{one}]\n"),
        rows => format!("plates = [\n  {},\n]\n", rows.join(",\n  ")),
    };
    let one = |p: String| format!("{{ panels = [{p}] }}");
    let [left, straight, right] = [Way::Left, Way::Straight, Way::Right].map(list);
    if !ways.part() {
        let (w, names) = match (left, right) {
            (Some(l), _) => (Way::Left, l),
            (_, r) => (Way::Right, r?),
        };
        // Several routes share an arrow without a name.
        let text = if names.len() == 1 { names } else { vec![] };
        let p = panel(w, &text, "");
        if w == Way::Left && a.wide && at_stop && far > EARLY {
            let red = format!("plates = [{{ ground = \"red\", panels = [{p}] }}]\n");
            return Some(("red", red));
        }
        return Some(("all turn", plates(&[one(p)])));
    }
    let short = |n: &Option<Vec<String>>| n.as_ref().is_none_or(|n| n.len() <= PANEL);
    let joined = |n: &[String]| vec![n.iter().map(|n| painted(n)).collect::<Vec<_>>().join(" & ")];
    let sides: Vec<(Way, Vec<String>)> = [(Way::Left, left), (Way::Right, right)]
        .into_iter()
        .filter_map(|(w, n)| Some((w, n?)))
        .collect();
    if let [(w, names)] = &sides[..] {
        if let Some(s) = straight.filter(|s| s.len() <= PANEL && names.len() == 1 && !ways.mixed) {
            let rows = [
                panel(Way::Straight, &joined(&s), "arrow_first"),
                panel(*w, &joined(names), ""),
            ];
            let text = format!(
                "plates = [{{ panels = [\n  {},\n] }}]\n",
                rows.join(",\n  ")
            );
            return Some(("some go straight", text));
        }
        return match names.len() {
            1 => Some(("some go straight", plates(&[one(panel(*w, names, ""))]))),
            2..=LIST => {
                let rows = wrap(&names.join(", "));
                Some((
                    "some go straight",
                    plates(&[one(panel(*w, &rows, "arrow_first"))]),
                ))
            }
            _ => None,
        };
    }
    if !sides.iter().all(|s| short(&Some(s.1.clone()))) {
        return None;
    }
    let text = if at_stop && sides.iter().all(|s| s.1.len() == 1) {
        let rows: Vec<String> = sides.iter().map(|(w, n)| one(panel(*w, n, ""))).collect();
        plates(&rows)
    } else {
        let rows: Vec<String> = sides
            .iter()
            .map(|(w, n)| panel(*w, &joined(n), "text_first"))
            .collect();
        format!(
            "plates = [{{ panels = [\n  {},\n] }}]\n",
            rows.join(",\n  ")
        )
    };
    Some(("left and right", text))
}

/// Breaks a list into rows of about ten letters.
fn wrap(s: &str) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match rows.last_mut() {
            Some(row) if row.len() + word.len() < 10 => *row = format!("{row} {word}"),
            _ => rows.push(word.to_owned()),
        }
    }
    rows
}
