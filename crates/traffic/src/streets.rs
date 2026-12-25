//! Lanes to drive on, built from the road graph where traffic needs them.

use std::ops::Range;
use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::world::*;
use rtd_world::Turn;
use rtd_world::surface::junction::{CROSSWALK_WIDTH, STOP_WIDTH};
use rtd_world::surface::ribbon::{Drift, continuation, minor, street};
use rustc_hash::FxHashMap;

use crate::geom::{Line, angle, apart, connect, xy};

/// One direction of a road edge.  Distances run in the travel direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Road(u32);

impl Road {
    pub fn new(edge: EdgeIx, forward: bool) -> Self {
        Self(edge.0 * 2 + forward as u32)
    }

    pub fn edge(self) -> EdgeIx {
        EdgeIx(self.0 / 2)
    }

    /// Travels along [`RoadEdge::points`].
    pub fn forward(self) -> bool {
        self.0 % 2 == 1
    }

    pub fn end(self, g: &RoadGraph) -> NodeIx {
        let e = &g.edges[self.edge().ix()];
        if self.forward() { e.to } else { e.from }
    }

    fn start(self, g: &RoadGraph) -> NodeIx {
        Self(self.0 ^ 1).end(g)
    }

    pub fn reverse(self) -> Self {
        Self(self.0 ^ 1)
    }
}

#[derive(Clone, Debug)]
pub struct Lane {
    pub kind: LaneKind,
    pub turns: u8,
    pub width: f64,
    /// Center, over the part of the road outside intersections.
    pub line: Line,
}

/// Where an intersection cuts a road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub road: Road,
    /// Meters along the road.
    pub at: f64,
}

#[derive(Clone, Debug)]
pub enum Next {
    /// Reaches an intersection, on an arm.
    Hub(JunctionIx, u8),
    Road(Road),
    End,
}

/// Lanes of one direction, without the parts inside intersections.
#[derive(Clone, Debug)]
pub struct Street {
    pub road: Road,
    /// Travel lanes, left to right.
    pub lanes: Vec<Lane>,
    pub class: RoadClass,
    pub link: bool,
    pub speed: f64,
    pub next: Next,
    /// Lane links to the next road; empty before an intersection.
    pub onward: Vec<Link>,
    /// Center of the parking lane at the right curb.
    pub parking: Option<Line>,
    /// Where cyclists ride, in meters left of the center of the last lane.
    pub ride: f64,
    pub one_way: bool,
}

impl Street {
    pub fn car_lanes(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.lanes.len()).filter(|&i| self.lanes[i].kind != LaneKind::Bus)
    }
}

/// Path from a lane into the next.
#[derive(Clone, Debug)]
pub struct Link {
    /// Positions in [`Street::lanes`].
    pub from: u8,
    pub to: u8,
    /// Meters before the end of the first lane, and after the start of the
    /// next, where the link's line starts and ends.
    pub leave: f64,
    pub enter: f64,
    pub line: Line,
    /// The first lane ends here, and squeezes into the next.
    pub ends: bool,
}

#[derive(Clone, Debug)]
pub struct Arm {
    /// Outward from the intersection.
    pub dir: DVec2,
    pub edge: EdgeIx,
    /// The intersection's node at which the arm starts.
    pub node: NodeIx,
    pub control: Control,
    /// Where arriving traffic stops, and where leaving traffic is clear.
    pub entry: Option<Cut>,
    pub exit: Option<Cut>,
    /// Ends of the crosswalk's center line, at the curbs.
    pub crosswalk: Option<(DVec2, DVec2)>,
    pub class: RoadClass,
    pub link: bool,
    pub name: Option<u32>,
    pub speed: f64,
}

#[derive(Clone, Debug)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    pub turn: Turn,
    /// Joins the way of a greater road beside this one, e.g., from a slip
    /// lane, and yields even on green.
    pub yields: bool,
    /// Signs forbid the turn, or one-way streets leave no way.  RTD's buses may
    /// have an exemption.
    pub banned: bool,
    /// Leads from a ramp or connector straight back to the road which the ramp
    /// left.
    pub back: bool,
    /// Links which cars may use; buses may use all.
    pub links: Vec<Link>,
    /// Gated grade crossings whose tracks the way crosses past the stop line,
    /// and the meters from the line where the tracks begin and end.
    pub tracks: Vec<(u32, f64, f64)>,
}

/// Tracks of a gated crossing.
pub(crate) struct LevelTracks {
    pub site: u32,
    pub center: DVec2,
    pub z: f64,
    pub rails: Vec<(DVec2, DVec2)>,
}

/// Stretches of a line which lie over tracks, each with the crossing.
fn over_tracks(line: &Line, near: &[&LevelTracks]) -> Vec<(u32, f64, f64)> {
    /// Stretches closer together than this leave no room between them.
    const ROOM: f64 = 9.0;
    /// From the middle of a track to where a vehicle is clear of a train.
    const SIDE: f64 = 4.0;
    let n = line.len().ceil().max(1.0) as usize;
    let step = line.len() / n as f64;
    let at = |i: usize| line.at(step * i as f64).0;
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p) > 0.0;
    let mut out: Vec<(u32, f64, f64)> = Vec::new();
    for i in 0..n {
        let (a, b) = (at(i).truncate(), at(i + 1).truncate());
        let level = near.iter().filter(|t| (at(i).z - t.z).abs() < 3.0);
        let crossed = level.filter(|t| {
            t.rails
                .iter()
                .any(|&(c, d)| side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b))
        });
        let site = crossed.min_by(|x, y| {
            let far = |t: &LevelTracks| t.center.distance_squared(a);
            far(x).total_cmp(&far(y))
        });
        let Some(t) = site else { continue };
        // Longer where the way and the tracks meet at a small angle.
        let clear = |j: &usize| {
            let p = at(*j).truncate();
            t.rails.iter().all(|r| apart(p, *r) > SIDE)
        };
        let start = (0..=i).rev().find(clear);
        let end = (i + 1..=n).find(clear);
        let start = start.map_or(-SIDE, |j| step * j as f64);
        let end = end.map_or(line.len() + SIDE, |j| step * j as f64);
        match out.last_mut() {
            Some(l) if l.0 == t.site && start - l.2 < ROOM => l.2 = end,
            _ => out.push((t.site, start, end)),
        }
    }
    out
}

impl Move {
    pub fn line(&self) -> &Line {
        &self.links[self.links.len() / 2].line
    }
}

/// An intersection.
#[derive(Clone, Debug)]
pub struct Hub {
    pub ix: JunctionIx,
    pub center: DVec2,
    pub radius: f64,
    pub arms: Vec<Arm>,
    pub moves: Vec<Move>,
    /// A ramp or a road joins or leaves at a shallow angle.
    pub merge: bool,
    /// Where each pair of moves crosses or joins, by position.
    zones: Vec<Option<Zone>>,
}

/// The stretch of one move's line which lies in the way of another move, in
/// meters from the stop line.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub start: f64,
    pub end: f64,
}

impl Hub {
    /// The move whose signal a vehicle obeys.  Moves the graph lacks follow
    /// the approach's through traffic.
    pub fn governing(&self, mv: Option<u8>, arm: Option<u8>) -> Option<usize> {
        mv.map(usize::from).or_else(|| {
            let arm = arm?;
            let mut own = (0..self.moves.len()).filter(|&m| self.moves[m].from == arm);
            let first = own.clone().next();
            own.find(|&m| !self.moves[m].banned).or(first)
        })
    }

    pub fn conflict(&self, a: usize, b: usize) -> bool {
        self.zone(a, b).is_some()
    }

    /// Where move `a` is in the way of move `b`.
    pub fn zone(&self, a: usize, b: usize) -> Option<Zone> {
        self.zones[a * self.moves.len() + b]
    }

    pub fn find(&self, from: usize, to: usize) -> Option<usize> {
        self.moves
            .iter()
            .position(|m| m.from as usize == from && m.to as usize == to)
    }
}

/// How far to look for the ends of an intersection's arms.
const REACH: f64 = 60.0;

pub fn travel(k: LaneKind) -> bool {
    matches!(k, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Curb return radius in meters.
fn corner_radius(e: &RoadEdge) -> f64 {
    match e.class {
        c if minor(c) => 3.0,
        _ if e.link => 12.0,
        _ if xy(e.points[0]).length() < 4500.0 => 4.6,
        RoadClass::Residential => 4.6,
        RoadClass::Tertiary => 6.0,
        _ => 8.5,
    }
}

/// An arm's centerline, outward, with the pavement's half width.
struct Outline {
    line: Line,
    half: Vec<f64>,
    chain: Vec<Road>,
    ends: NodeIx,
}

impl Outline {
    fn outside(&self, p: DVec2) -> f64 {
        let l = &self.line;
        (1..l.p.len())
            .map(|i| {
                let a = l.p[i - 1].truncate();
                let d = l.p[i].truncate() - a;
                let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                p.distance(a + d * t) - self.half[i - 1] - (self.half[i] - self.half[i - 1]) * t
            })
            .fold(f64::MAX, f64::min)
    }

    fn half_at(&self, s: f64) -> f64 {
        self.half[self
            .line
            .s
            .partition_point(|&d| d < s)
            .min(self.half.len() - 1)]
    }
}

/// Builds streets and intersections on demand, and keeps them.
pub struct Streets {
    pub graph: Arc<RoadGraph>,
    streets: FxHashMap<Road, Arc<Street>>,
    pub(crate) hubs: FxHashMap<JunctionIx, Arc<Hub>>,
    arms: FxHashMap<JunctionIx, Arc<Vec<Arm>>>,
    /// Set before the first use of [`Self::hub`].
    pub(crate) level: Vec<LevelTracks>,
}

/// The road which carries on past the end of `road`, or, for `behind`, which
/// leads up to the start.  Where a busway splits off, other traffic goes
/// straight on.
fn carries_on(g: &RoadGraph, road: Road, behind: bool) -> Option<Road> {
    let node = if behind { road.start(g) } else { road.end(g) };
    if let Some(e) = continuation(g, road.edge(), node) {
        let r = &g.edges[e.ix()];
        let forward = if behind { r.to } else { r.from } == node;
        return Some(Road::new(e, forward));
    }
    let way = |r: Road| {
        let p = &g.edges[r.edge().ix()].points;
        let n = p.len();
        // Which end of the points lies at the node.
        let last = (g.edges[r.edge().ix()].to == node) == (n > 1);
        let d = if last {
            xy(p[n - 1]) - xy(p[n - 2])
        } else {
            xy(p[1]) - xy(p[0])
        };
        (if r.forward() { d } else { -d }).normalize_or_zero()
    };
    let class = |e: EdgeIx| g.edges[e.ix()].class;
    let bus = class(road.edge()) == RoadClass::Busway;
    let mine = way(road);
    let mut best: Option<(bool, f64, Road)> = None;
    for &e in &g.nodes[node.ix()].edges {
        let r = &g.edges[e.ix()];
        if e == road.edge() || !street(r.class) || r.points.len() < 2 || r.from == r.to {
            continue;
        }
        let on = Road::new(e, if behind { r.to } else { r.from } == node);
        let open = r
            .lanes
            .iter()
            .any(|l| travel(l.kind) && l.forward == on.forward());
        let along = way(on).dot(mine);
        if !open || along < 0.3 {
            continue;
        }
        let fits = bus || r.class != RoadClass::Busway;
        if best.is_none_or(|b| (fits, along) > (b.0, b.1)) {
            best = Some((fits, along, on));
        }
    }
    best.map(|b| b.2)
}

impl Streets {
    pub fn new(graph: Arc<RoadGraph>) -> Self {
        Self {
            graph,
            streets: FxHashMap::default(),
            hubs: FxHashMap::default(),
            arms: FxHashMap::default(),
            level: vec![],
        }
    }

    /// A street which has been in use.
    pub fn known(&self, road: Road) -> Option<&Arc<Street>> {
        self.streets.get(&road)
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<Street>> {
        self.streets.values()
    }

    pub fn edge(&self, road: Road) -> &RoadEdge {
        &self.graph.edges[road.edge().ix()]
    }

    fn length(&self, e: EdgeIx) -> f64 {
        let p = &self.graph.edges[e.ix()].points;
        p.windows(2).map(|w| xy(w[0]).distance(xy(w[1]))).sum()
    }

    fn outline(&self, node: NodeIx, edge: EdgeIx) -> Outline {
        let g = &*self.graph;
        let (mut points, mut half, mut chain) = (Vec::new(), Vec::new(), Vec::new());
        let (mut at, mut e) = (node, edge);
        let mut len = 0.0;
        loop {
            let r = &g.edges[e.ix()];
            let outward = r.from == at;
            let mut p: Vec<_> = r
                .points
                .iter()
                .map(|p| DVec3::from(p.map(f64::from)))
                .collect();
            if !outward {
                p.reverse();
            }
            points.push((p, r.width() as f64 / 2.0));
            chain.push(Road::new(e, outward));
            len += self.length(e);
            at = if outward { r.to } else { r.from };
            if len > REACH || at == node || chain.len() > 8 {
                break;
            }
            match continuation(g, e, at) {
                Some(n) => e = n,
                None => break,
            }
        }
        let line = Line::new(points.iter().flat_map(|(p, _)| p.iter().copied()));
        let mut i = 0;
        let mut left = points[0].0.len();
        for _ in 0..line.p.len() {
            half.push(points[i].1);
            left -= 1;
            if left <= 1 && i + 1 < points.len() {
                i += 1;
                left = points[i].0.len();
            }
        }
        Outline {
            line,
            half,
            chain,
            ends: at,
        }
    }

    /// Follows the streets' drawing rules for trims, crosswalks, and stop
    /// lines, so vehicles stop where the lines are.
    fn arms(&mut self, ix: JunctionIx) -> Arc<Vec<Arm>> {
        if let Some(a) = self.arms.get(&ix) {
            return a.clone();
        }
        let g = self.graph.clone();
        let j = &g.junctions[ix.ix()];
        let mut outer: Vec<(NodeIx, EdgeIx, Outline)> = Vec::new();
        let mut inner: Vec<Outline> = Vec::new();
        for &n in &j.nodes {
            for &e in &g.nodes[n.ix()].edges {
                let r = &g.edges[e.ix()];
                if !street(r.class) || r.points.len() < 2 || r.from == r.to {
                    continue;
                }
                let o = self.outline(n, e);
                if o.line.len() < REACH && o.ends != n && j.nodes.contains(&o.ends) {
                    inner.push(o);
                } else {
                    outer.push((n, e, o));
                }
            }
        }
        let heads: Vec<DVec2> = outer.iter().map(|o| o.2.line.at(8.0).1).collect();
        let control = |n: NodeIx, e: EdgeIx| {
            let r = &g.edges[e.ix()];
            if r.to == n {
                r.control_to
            } else {
                r.control_from
            }
        };
        let merge = heads.iter().all(|d| d.dot(heads[0]).abs() > 0.8)
            && outer
                .iter()
                .all(|&(n, e, _)| matches!(control(n, e), Control::None | Control::Yield));
        let ends: Vec<_> = outer.iter().map(|&(n, e, _)| (n, e)).collect();
        let reach: Vec<f64> = (0..outer.len())
            .map(|i| self.crossed(j, &outer, &heads, &ends, i))
            .collect();
        let mut arms = Vec::new();
        for (i, (n, e, o)) in outer.iter().enumerate() {
            let edge = &g.edges[e.ix()];
            let control = control(*n, *e);
            let len = o.line.len();
            let mut trim = reach[i];
            let mut s = 0.0;
            while !merge && s < len.min(45.0) {
                let (p, t) = o.line.at(s);
                let side = t.perp() * (o.half_at(s) - 0.15).max(0.5);
                let inside = |q: DVec2| {
                    inner.iter().any(|o| o.outside(q) < 0.0)
                        || outer.iter().enumerate().any(|(k, o)| {
                            k != i && heads[k].dot(heads[i]) < 0.9 && o.2.outside(q) < 0.0
                        })
                };
                if inside(p.truncate() + side) || inside(p.truncate() - side) {
                    trim = s.max(trim);
                }
                s += 0.5;
            }
            let mut walk = None;
            let mut stop = None;
            if !merge {
                let base = if trim > 0.0 { trim + 0.5 } else { 0.0 };
                trim = (base + corner_radius(edge) * 0.55).min(len * 0.8);
                walk = self.crosswalk(o, trim, j.control, edge);
                if control != Control::None {
                    let clear = walk.map_or(trim, |c| c + CROSSWALK_WIDTH / 2.0);
                    stop = Some(clear + 1.2 + STOP_WIDTH);
                }
            }
            // Between close intersections, both share the road.
            let between = self.to_junction(*n, *e);
            // Meters outward to a cut on one road of the chain.
            let cut = |out: f64, arriving: bool| {
                let out = out.min(between * if arriving { 0.62 } else { 0.32 });
                let mut base = 0.0;
                let mut last = None;
                for &r in &o.chain {
                    let whole = self.length(r.edge());
                    // Leave something of a short road to drive on.
                    let at = (out - base).clamp(0.0, whole * 0.9);
                    last = Some(if arriving {
                        Cut {
                            road: r.reverse(),
                            at: whole - at,
                        }
                    } else {
                        Cut { road: r, at }
                    });
                    base += whole;
                    if out < base - 1.0f64.min(whole * 0.05) {
                        break;
                    }
                }
                last.filter(|c| {
                    let e = &g.edges[c.road.edge().ix()];
                    e.lanes
                        .iter()
                        .any(|l| travel(l.kind) && l.forward == c.road.forward())
                })
            };

            arms.push(Arm {
                dir: heads[i],
                edge: *e,
                node: *n,
                control,
                entry: cut(stop.unwrap_or(trim + 0.8), true),
                exit: cut(walk.map_or(trim, |w| w + CROSSWALK_WIDTH / 2.0), false),
                crosswalk: walk.map(|c| {
                    let (p, t) = o.line.at(c);
                    let side = t.perp() * o.half_at(c);
                    (p.truncate() + side, p.truncate() - side)
                }),
                class: edge.class,
                link: edge.link,
                name: edge.name,
                speed: edge.speed_limit as f64,
            });
        }
        let arms = Arc::new(arms);
        self.arms.insert(ix, arms.clone());
        arms
    }

    /// How far out traffic crosses arm `i`, one half of a divided street, on
    /// the way between side streets which do not face each other.
    fn crossed(
        &self,
        j: &Junction,
        outer: &[(NodeIx, EdgeIx, Outline)],
        heads: &[DVec2],
        ends: &[(NodeIx, EdgeIx)],
        i: usize,
    ) -> f64 {
        let g = &*self.graph;
        let line = &outer[i].2.line;
        let far = line.len().min(45.0);
        // Meters out and to the left.
        let from = |p: DVec2| {
            let (q, t) = line.at(0.0);
            let r = p - q.truncate();
            (r.dot(t), t.perp_dot(r))
        };
        let left = |k: usize| from(outer[k].2.line.at(12.0).0.truncate()).1;
        let sides: Vec<usize> = (0..outer.len())
            .filter(|&k| k != i && heads[k].dot(heads[i]).abs() < 0.9)
            .collect();
        let mut out: f64 = 0.0;
        for &a in &sides {
            let (node, edge) = ends[a];
            let r = &g.edges[edge.ix()];
            let arrives = |l: &rtd_core::world::Lane| travel(l.kind) && l.forward == (r.to == node);
            if !r.lanes.iter().any(arrives) {
                continue;
            }
            for (b, way) in self.ways_out(j, ends, a) {
                if !sides.contains(&b) || left(a) * left(b) > 0.0 {
                    continue;
                }
                // The way runs along the other half for a while, so drivers
                // cut across.  A wide median leaves room to turn twice.
                for e in way {
                    let p = &g.edges[e.ix()].points;
                    let (p, q) = (xy(p[0]), xy(p[p.len() - 1]));
                    let ((s, x), (t, y)) = (from(p), from(q));
                    let along = (t - s).abs() > 0.9 * p.distance(q) && x.abs().max(y.abs()) < 15.0;
                    if along && s.min(t) > -10.0 && s.max(t) > 6.0 && s.max(t) < far {
                        out = out.max((s.max(t) + outer[b].2.half_at(0.0)).min(far));
                    }
                }
            }
        }
        out
    }

    /// Meters from a node along an edge to the next intersection.
    fn to_junction(&self, node: NodeIx, edge: EdgeIx) -> f64 {
        let g = &*self.graph;
        let (mut at, mut e, mut len) = (node, edge, 0.0);
        for _ in 0..8 {
            let r = &g.edges[e.ix()];
            len += self.length(e);
            at = if r.from == at { r.to } else { r.from };
            if g.nodes[at.ix()].junction.is_some() {
                return len;
            }
            match continuation(g, e, at) {
                Some(n) if len < 2.0 * REACH => e = n,
                _ => break,
            }
        }
        f64::INFINITY
    }

    /// Names and numbers of the roads at the far end of a one-way ramp or
    /// connector.
    fn far_names(&self, node: NodeIx, edge: EdgeIx) -> Vec<u32> {
        let g = &*self.graph;
        let (mut at, mut e) = (node, edge);
        for _ in 0..8 {
            let r = &g.edges[e.ix()];
            let both = r.lanes.iter().any(|l| l.forward) && r.lanes.iter().any(|l| !l.forward);
            if both || !r.link && (r.name.is_some() || r.ref_.is_some()) {
                return Vec::new();
            }
            at = if r.from == at { r.to } else { r.from };
            if g.nodes[at.ix()].junction.is_some() {
                let others = g.nodes[at.ix()].edges.iter().filter(|&&o| o != e);
                return others
                    .map(|o| &g.edges[o.ix()])
                    .filter(|o| street(o.class) && !o.link)
                    .flat_map(|o| [o.name, o.ref_])
                    .flatten()
                    .collect();
            }
            match continuation(g, e, at) {
                Some(n) => e = n,
                None => break,
            }
        }
        Vec::new()
    }

    fn crosswalk(&self, o: &Outline, trim: f64, control: Control, r: &RoadEdge) -> Option<f64> {
        let mut s = 0.0;
        for &road in &o.chain {
            s += self.length(road.edge());
            if s > trim + 16.0 {
                break;
            }
            if self.graph.nodes[road.end(&self.graph).ix()].crosswalk {
                return Some(s.max(trim + CROSSWALK_WIDTH / 2.0));
            }
        }
        let urban = r.class > RoadClass::Trunk && !r.link && r.speed_limit < 20.5;
        (control == Control::Signal && urban).then_some(trim + CROSSWALK_WIDTH / 2.0 + 0.3)
    }

    /// The intersection's cut across a road, looking along the travel
    /// direction, or against the direction for `behind`.
    fn cut(&mut self, road: Road, behind: bool) -> Option<(JunctionIx, u8, Cut)> {
        let g = self.graph.clone();
        let (mut at, mut len) = (road, 0.0);
        for _ in 0..8 {
            let node = if behind { at.start(&g) } else { at.end(&g) };
            if let Some(j) = g.nodes[node.ix()].junction {
                let arms = self.arms(j);
                let i = arms.iter().position(|a| {
                    a.edge == at.edge() && (if behind { a.exit } else { a.entry }).is_some()
                })?;
                let cut = if behind { arms[i].exit } else { arms[i].entry }?;
                return Some((j, i as u8, cut));
            }
            if at != road {
                len += self.length(at.edge());
            }
            at = carries_on(&g, at, behind)?;
            if len > REACH {
                return None;
            }
        }
        None
    }

    /// Lanes of a road, or `None` when the road lies inside an intersection or
    /// carries no traffic in the direction.
    pub fn street(&mut self, road: Road) -> Option<Arc<Street>> {
        if let Some(s) = self.streets.get(&road) {
            return Some(s.clone());
        }
        let g = self.graph.clone();
        let e = &g.edges[road.edge().ix()];
        let whole = self.length(road.edge());
        let (ahead, behind) = (self.cut(road, false), self.cut(road, true));
        if ahead.is_none() && behind.is_none() && self.interior(road) {
            return None;
        }
        let mut start = 0.0;
        let mut end = whole;
        if let Some((_, _, c)) = behind {
            if c.road == road {
                start = c.at;
            } else if self.beyond(road, c.road, true) {
                return None;
            }
        }
        let mut next = Next::End;
        match ahead {
            Some((j, arm, c)) if c.road == road => {
                end = c.at;
                next = Next::Hub(j, arm);
            }
            Some((_, _, c)) if self.beyond(road, c.road, false) => return None,
            _ => {
                if let Some(r) = carries_on(&g, road, false) {
                    next = Next::Road(r);
                }
            }
        }
        let short = end - start < 0.5;
        if short {
            let mid = ((start + end) / 2.0).clamp(0.3, (whole - 0.3).max(0.3));
            (start, end) = (mid - 0.25, mid + 0.25);
        }
        let drift = Drift::new(&g, road.edge());
        let mut lanes: Vec<Lane> = (0..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == road.forward())
            .map(|i| Lane {
                kind: e.lanes[i].kind,
                turns: e.lanes[i].turns,
                width: e.lanes[i].width as f64,
                line: lane_line(e, i, &drift, road.forward(), start..end),
            })
            .collect();
        if lanes.is_empty() {
            return None;
        }
        // A short road between two intersections may lie askew, and long curves
        // through both would swing wide.
        if let Some(t) = short.then(|| self.way_past(road)).flatten() {
            for l in &mut lanes {
                let half = l.line.len() / 2.0;
                let (p, u) = l.line.at(half);
                if t.dot(u) > 0.8 {
                    let d = (t * half).extend(0.0);
                    l.line = Line::new([p - d, p + d]);
                }
            }
        }
        if !road.forward() {
            lanes.reverse();
        }
        let curb = if road.forward() { e.lanes.len() - 1 } else { 0 };
        let ride = ride(e, road.forward());
        let mut s = Street {
            road,
            lanes,
            class: e.class,
            link: e.link,
            speed: e.speed_limit as f64,
            next,
            onward: vec![],
            parking: (e.lanes[curb].kind == LaneKind::Parking)
                .then(|| lane_line(e, curb, &drift, road.forward(), start..end)),
            ride,
            one_way: e
                .lanes
                .iter()
                .all(|l| !travel(l.kind) || l.forward == road.forward()),
        };
        if let Next::Road(n) = s.next {
            // Only the lanes' shapes matter here, so the next street's own
            // links stay out of the recursion.
            match self.bare(n) {
                Some(t) => s.onward = onward(&s, &t),
                None => s.next = Next::End,
            }
        }
        let s = Arc::new(s);
        self.streets.insert(road, s.clone());
        Some(s)
    }

    /// Like [`Self::street`], without links.
    fn bare(&mut self, road: Road) -> Option<Arc<Street>> {
        if let Some(s) = self.streets.get(&road) {
            return Some(s.clone());
        }
        let g = self.graph.clone();
        let e = &g.edges[road.edge().ix()];
        let whole = self.length(road.edge());
        let end = match self.cut(road, false) {
            Some((_, _, c)) if c.road == road => c.at,
            Some((_, _, c)) if self.beyond(road, c.road, false) => return None,
            _ => whole,
        };
        let drift = Drift::new(&g, road.edge());
        let mut lanes: Vec<Lane> = (0..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == road.forward())
            .map(|i| Lane {
                kind: e.lanes[i].kind,
                turns: e.lanes[i].turns,
                width: e.lanes[i].width as f64,
                line: lane_line(e, i, &drift, road.forward(), 0.0..end.max(0.5)),
            })
            .collect();
        if lanes.is_empty() {
            return None;
        }
        if !road.forward() {
            lanes.reverse();
        }
        Some(Arc::new(Street {
            road,
            lanes,
            class: e.class,
            link: e.link,
            speed: e.speed_limit as f64,
            next: Next::End,
            onward: vec![],
            parking: None,
            ride: 0.0,
            one_way: false,
        }))
    }

    /// The lanes of a road from a cut on into the intersection, in the order of
    /// [`Street::lanes`].
    fn inside(&self, cut: Cut, behind: bool) -> Vec<Line> {
        let (road, e) = (cut.road, self.edge(cut.road));
        let whole = self.length(road.edge());
        let within = if behind { 0.0..cut.at } else { cut.at..whole };
        if within.end - within.start < 1.0 {
            return Vec::new();
        }
        let drift = Drift::new(&self.graph, road.edge());
        let mut lines: Vec<Line> = (0..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == road.forward())
            .map(|i| lane_line(e, i, &drift, road.forward(), within.clone()))
            .collect();
        if !road.forward() {
            lines.reverse();
        }
        lines
    }

    /// The direction from the road before to the road after.
    fn way_past(&self, road: Road) -> Option<DVec2> {
        const OUT: f64 = 12.0;
        let g = &*self.graph;
        let point = |behind: bool| {
            let r = carries_on(g, road, behind)?;
            let points = &g.edges[r.edge().ix()].points;
            let line = Line::new(points.iter().map(|p| DVec3::from(p.map(f64::from))));
            let from_end = r.forward() == behind;
            let s = if from_end { line.len() - OUT } else { OUT };
            Some(line.at(s.clamp(0.0, line.len())).0.truncate())
        };
        (point(false)? - point(true)?).try_normalize()
    }

    /// Whether a road connects two nodes of one intersection.
    fn interior(&self, road: Road) -> bool {
        let g = &*self.graph;
        let mut len = self.length(road.edge());
        let mut reach = |behind: bool| {
            let mut at = road;
            for _ in 0..8 {
                let node = if behind { at.start(g) } else { at.end(g) };
                if let Some(j) = g.nodes[node.ix()].junction {
                    return Some(j);
                }
                at = carries_on(g, at, behind)?;
                len += self.length(at.edge());
            }
            None
        };
        let ends = (reach(false), reach(true));
        ends.0.is_some() && ends.0 == ends.1 && len < REACH
    }

    /// Whether `road` lies between a cut on another road and the intersection.
    fn beyond(&self, road: Road, cut: Road, behind: bool) -> bool {
        // The cut's road comes first when walking from the intersection
        // outward only if `road` lies outside of the cut.
        let g = &*self.graph;
        let mut at = road;
        for _ in 0..8 {
            let node = if behind { at.end(g) } else { at.start(g) };
            if g.nodes[node.ix()].junction.is_some() {
                return false;
            }
            let Some(next) = carries_on(g, at, !behind) else {
                return false;
            };
            at = next;
            if at == cut {
                return true;
            }
        }
        false
    }

    /// Arms which cars may leave by after they enter by arm `i`, and the edges
    /// in between.
    fn ways_out(
        &self,
        j: &Junction,
        arms: &[(NodeIx, EdgeIx)],
        i: usize,
    ) -> Vec<(usize, Vec<EdgeIx>)> {
        let g = &*self.graph;
        let mut out = Vec::new();
        // Edges with the node at their end, and the step before.
        let mut seen = vec![(arms[i].1, arms[i].0, 0)];
        let mut next = 0;
        while let Some(&(from, node, _)) = seen.get(next) {
            let here = next;
            next += 1;
            for &e in &g.nodes[node.ix()].edges {
                let r = &g.edges[e.ix()];
                if e == from || !street(r.class) || g.forbids(from, node, e, false) {
                    continue;
                }
                let forward = r.from == node;
                let open = r
                    .lanes
                    .iter()
                    .any(|l| travel(l.kind) && l.forward == forward);
                if !open {
                    continue;
                }
                let arm = arms.iter().position(|&a| a == (node, e));
                if let Some(k) = arm {
                    let mut way = Vec::new();
                    let mut at = here;
                    while at > 0 {
                        way.push(seen[at].0);
                        at = seen[at].2;
                    }
                    out.push((k, way));
                    continue;
                }
                // Between two nodes of the intersection, maybe past a crosswalk.
                let end = if forward { r.to } else { r.from };
                let inner = j.nodes.contains(&end) || continuation(g, e, end).is_some();
                let new = !seen.iter().any(|s| (s.0, s.1) == (e, end));
                if inner && new && seen.len() < 64 {
                    seen.push((e, end, here));
                }
            }
        }
        out
    }

    /// Whether a link leads from one half of a divided street into the other.
    fn doubles_back(&self, from: &Arm, to: &Arm) -> bool {
        let g = &*self.graph;
        if !from.link || to.name.is_none() {
            return false;
        }
        let mut at = Road::new(from.edge, g.edges[from.edge.ix()].to == from.node);
        for _ in 0..8 {
            match carries_on(g, at, true) {
                Some(b) => at = b,
                None => break,
            }
        }
        let start = at.start(g);
        g.nodes[start.ix()].edges.iter().any(|&e| {
            let r = &g.edges[e.ix()];
            if r.name != to.name || r.to != start || r.points.len() < 2 {
                return false;
            }
            let n = r.points.len();
            let along = xy(r.points[n - 1]) - xy(r.points[n - 2]);
            along.normalize_or_zero().dot(to.dir) < -0.6
        })
    }

    pub fn hub(&mut self, ix: JunctionIx) -> Arc<Hub> {
        if let Some(h) = self.hubs.get(&ix) {
            return h.clone();
        }
        let arms = self.arms(ix);
        let j = &self.graph.clone().junctions[ix.ix()];
        let streets: Vec<_> = arms
            .iter()
            .map(|a| {
                let mut find = |c: Option<Cut>| c.and_then(|c| self.street(c.road));
                (find(a.entry), find(a.exit))
            })
            .collect();
        let merge = arms
            .iter()
            .all(|a| a.dir.dot(arms[0].dir).abs() > 0.8 && a.crosswalk.is_none())
            && arms
                .iter()
                .all(|a| matches!(a.control, Control::None | Control::Yield));
        let mut moves: Vec<Move> = Vec::new();
        let mut followed: Vec<(usize, Vec<Link>)> = Vec::new();
        let pair = |m: &Move| (m.from, m.to);
        // Which lanes a way takes where ways part or join: the first lane of
        // `whole`, for a way of `part` lanes among others.  A road which `goes_on`
        // at the right loses lanes at the right edge.
        let window =
            |whole: &Street, part: &Street, others: Vec<(f64, usize)>, side: f64, goes_on: bool| {
                let (n, own) = (whole.lanes.len(), part.lanes.len().min(whole.lanes.len()));
                let total: usize = others.iter().map(|o| o.1).sum();
                let before: usize = others.iter().filter(|o| o.0 > side).map(|o| o.1).sum();
                let first = if goes_on && others.iter().all(|o| o.0 >= side) {
                    before.min(n - own)
                } else if total > own {
                    (before * (n - own)).div_ceil(total - own).min(n - own)
                } else {
                    0
                };
                if others.len() < 2 {
                    0..n
                } else {
                    first..first + own
                }
            };
        // How far left a way lies, some way out.
        let side = |along: DVec2, s: &Street, exit: bool| {
            let at = |l: &Lane| {
                let out = l.line.len().min(50.0);
                let p = l.line.at(if exit { out } else { l.line.len() - out }).0;
                along.perp_dot(p.truncate())
            };
            (at(&s.lanes[0]) + at(&s.lanes[s.lanes.len() - 1])) / 2.0
        };
        let ends: Vec<_> = arms.iter().map(|a| (a.node, a.edge)).collect();
        let names: Vec<_> = ends.iter().map(|&(n, e)| self.far_names(n, e)).collect();
        for (i, (entry, _)) in streets.iter().enumerate() {
            let Some(entry) = entry else { continue };
            // Around the nose of a median, back onto the same street.
            let returns = |k: usize| {
                let bend = angle(-arms[i].dir, arms[k].dir).abs().to_degrees();
                bend > 120.0 && arms[k].name.is_some() && arms[k].name == arms[i].name
            };
            let mut turns: Vec<_> = (0..arms.len())
                .filter(|&k| k != i && arms[k].edge != arms[i].edge && !returns(k))
                .filter_map(|k| {
                    let exit = streets[k].1.as_ref()?;
                    let turn = Turn::from_angle(angle(-arms[i].dir, arms[k].dir));
                    (turn != Turn::UTurn).then_some((k, turn, exit))
                })
                .collect();
            let ways = self.ways_out(j, &ends, i);
            let mut legal: Vec<usize> = ways.into_iter().map(|w| w.0).collect();
            // Nobody takes a crossover only to drive back.
            let back = |k: usize| self.doubles_back(&arms[i], &arms[k]);
            if legal.iter().any(|&k| !back(k)) {
                legal.retain(|&k| !back(k));
            }
            // A street which bends, e.g., where the halves of a divided road
            // part, still goes on.
            if !turns.iter().any(|t| t.1 == Turn::Through) {
                let bend = |k: usize| angle(-arms[i].dir, arms[k].dir).abs().to_degrees();
                let same = |k: usize| {
                    arms[k].name.is_some()
                        && arms[k].name == arms[i].name
                        && arms[k].link == arms[i].link
                };
                let on = turns
                    .iter_mut()
                    .filter(|t| same(t.0) && bend(t.0) < 65.0 && legal.contains(&t.0));
                if let Some(t) = on.min_by(|a, b| bend(a.0).total_cmp(&bend(b.0))) {
                    t.1 = Turn::Through;
                }
            }
            if !turns.iter().any(|t| legal.contains(&t.0)) {
                // Rather a mistake in the map than a trap.
                legal = (0..arms.len()).collect();
            }
            let through = turns.iter().any(|t| t.1 == Turn::Through);
            for &(k, turn, exit) in &turns {
                let parts = turn == Turn::Through && {
                    let same = |t: &&(usize, Turn, &Arc<Street>)| t.1 == Turn::Through;
                    merge || turns.iter().filter(same).count() > 1
                };
                let links = if parts {
                    let along = -arms[i].dir;
                    let exits = turns.iter().filter(|t| t.1 == Turn::Through);
                    let exits = exits.map(|t| (side(along, t.2, true), t.2.lanes.len()));
                    let at = side(along, exit, true);
                    let from = window(entry, exit, exits.collect(), at, !arms[k].link);
                    let entries = streets.iter().enumerate().filter_map(|(m, s)| {
                        let s = s.0.as_ref()?;
                        let joins =
                            (-arms[m].dir).dot(arms[k].dir) > 0.7 && arms[m].edge != arms[k].edge;
                        joins.then(|| (side(along, s, false), s.lanes.len()))
                    });
                    let at = side(along, entry, false);
                    let to = window(exit, entry, entries.collect(), at, false);
                    parallel(entry, from, exit, to)
                } else {
                    let gentle = arms[i].control == Control::None;
                    let mut out = links(entry, exit, turn, through, gentle);
                    if turn == Turn::Through && !arms[i].link && !arms[k].link {
                        let rest = |cut: Option<Cut>, s: &Street, behind: bool| {
                            let askew = s.lanes[0].line.len() < 1.0;
                            cut.filter(|_| !askew).map(|c| self.inside(c, behind))
                        };
                        let a = rest(arms[i].entry, entry, false).unwrap_or_default();
                        let b = rest(arms[k].exit, exit, true).unwrap_or_default();
                        let before = out.clone();
                        let mut all = true;
                        for l in &mut out {
                            let (i, k) = (l.from as usize, l.to as usize);
                            let from = (&entry.lanes[i].line, a.get(i));
                            let to = (&exit.lanes[k].line, b.get(k));
                            all &= follow(l, from, to, gentle);
                        }
                        if all && !before.is_empty() {
                            followed.push((moves.len(), before));
                        } else {
                            out = before;
                        }
                    }
                    out
                };
                if !links.is_empty() {
                    moves.push(Move {
                        from: i as u8,
                        to: k as u8,
                        turn,
                        yields: false,
                        banned: !legal.contains(&k),
                        back: names[i].iter().any(|n| names[k].contains(n)),
                        links,
                        tracks: vec![],
                    });
                }
            }
        }
        // Lanes which bend within an intersection can lead one direction into
        // the way of the other.  Of each two, keep what leaves the most room.
        while let Some((m, old)) = followed.pop() {
            let back = (moves[m].to, moves[m].from);
            let Some(o) = moves.iter().position(|o| pair(o) == back) else {
                continue;
            };
            let other = followed.iter().position(|f| f.0 == o);
            let other = other.map(|k| followed.swap_remove(k).1);
            let mut best = (room(&moves[m].links, &moves[o].links), false, false);
            let mut weigh = |a: &[Link], b: &[Link], choice: (bool, bool)| {
                let room = room(a, b);
                if room > best.0 + 0.1 {
                    best = (room, choice.0, choice.1);
                }
            };
            weigh(&old, &moves[o].links, (true, false));
            if let Some(other) = &other {
                weigh(&moves[m].links, other, (false, true));
                weigh(&old, other, (true, true));
            }
            if best.1 {
                moves[m].links = old;
            }
            if let Some(other) = other.filter(|_| best.2) {
                moves[o].links = other;
            }
        }
        for (i, (entry, _)) in streets.iter().enumerate() {
            let Some(entry) = entry else { continue };
            stray(i as u8, entry, &streets, merge, &mut moves);
        }
        let n = moves.len();
        let mut zones = vec![None; n * n];
        for a in 0..n {
            for b in 0..a {
                if moves[a].from == moves[b].from {
                    continue;
                }
                if let Some((x, y)) = overlap(&moves[a], &moves[b]) {
                    zones[a * n + b] = Some(x);
                    zones[b * n + a] = Some(y);
                }
            }
        }
        for a in 0..n {
            let weigh = |m: usize| {
                let arm = &arms[moves[m].from as usize];
                let lanes = streets[moves[m].from as usize]
                    .0
                    .as_ref()
                    .map_or(0, |s| s.lanes.len());
                (arm.link, arm.class, usize::MAX - lanes, m)
            };
            moves[a].yields = moves[a].banned
                || (0..n).any(|b| {
                    let (x, y) = (&arms[moves[a].from as usize], &arms[moves[b].from as usize]);
                    zones[a * n + b].is_some() && x.dir.dot(y.dir) > 0.3 && weigh(b) < weigh(a)
                });
        }
        let center = DVec2::new(j.center[0] as f64, j.center[1] as f64);
        let radius = arms
            .iter()
            .flat_map(|a| a.crosswalk)
            .map(|c| c.0.distance(center).max(c.1.distance(center)))
            .chain(
                moves
                    .iter()
                    .map(|m| m.line().p[0].truncate().distance(center)),
            )
            .fold(8.0, f64::max);
        let near = |t: &&LevelTracks| t.center.distance(center) < radius + 35.0;
        let near: Vec<&LevelTracks> = self.level.iter().filter(near).collect();
        for m in &mut moves {
            m.tracks = over_tracks(m.line(), &near);
        }
        let hub = Arc::new(Hub {
            ix,
            center,
            radius,
            arms: (*arms).clone(),
            moves,
            merge,
            zones,
        });
        self.hubs.insert(ix, hub.clone());
        hub
    }
}

/// Stretches where vehicles on two moves would touch.
fn overlap(a: &Move, b: &Move) -> Option<(Zone, Zone)> {
    const CLEAR: f64 = 2.4;
    // Oncoming traffic passes closely in narrow places.
    const ONCOMING: f64 = 2.1;
    let mut out: Option<(Zone, Zone)> = None;
    let grow = |z: &mut Zone, s: f64| {
        z.start = z.start.min(s);
        z.end = z.end.max(s);
    };
    let sample = |l: &Line| -> Vec<(f64, DVec2, DVec2)> {
        let n = (l.len() / 1.5).ceil().max(1.0);
        (0..=n as usize)
            .map(|i| l.len() * i as f64 / n)
            .map(|s| {
                let (p, t) = l.at(s);
                (s, p.truncate(), t)
            })
            .collect()
    };
    for l in &a.links {
        let p = sample(&l.line);
        for m in &b.links {
            for (t, q, e) in sample(&m.line) {
                for &(s, p, d) in &p {
                    let clear = if d.dot(e) < -0.8 { ONCOMING } else { CLEAR };
                    if p.distance_squared(q) < clear * clear {
                        let (x, y) = out
                            .get_or_insert((Zone { start: s, end: s }, Zone { start: t, end: t }));
                        grow(x, s);
                        grow(y, t);
                    }
                }
            }
        }
    }
    out
}

/// Center of a lane along the travel direction, beside a part of the edge's
/// centerline.
fn lane_line(e: &RoadEdge, lane: usize, drift: &Drift, forward: bool, within: Range<f64>) -> Line {
    let mut middle: Vec<_> = e
        .points
        .iter()
        .map(|p| DVec3::from(p.map(f64::from)))
        .collect();
    // Lanes beside a short jog would fold.
    let mut i = 1;
    while i + 1 < middle.len() {
        let (a, b) = (middle[i] - middle[i - 1], middle[i + 1] - middle[i]);
        let (a, b) = (a.truncate(), b.truncate());
        if a.length().max(b.length()) < 5.0 && a.angle_to(b).abs() > 0.8 {
            middle.remove(i);
        } else {
            i += 1;
        }
    }
    let center = Line::new(middle);
    let base = e.lane_offset(lane) as f64;
    let mut stations: Vec<f64> = center.s.clone();
    if drift.widest().is_some() {
        // Lanes shift within 45 m of either end.
        for i in 0..=9 {
            let d = i as f64 * 5.0;
            stations.extend([d, center.len() - d].into_iter().filter(|d| *d >= 0.0));
        }
    }
    stations.sort_by(f64::total_cmp);
    let n = center.p.len();
    let mut points: Vec<_> = stations
        .into_iter()
        .map(|s| {
            let s = s.clamp(0.0, center.len());
            let (p, t) = center.at(s);
            // Average the directions at a corner, and keep the width.
            let i = center.s.partition_point(|&d| d < s - 1e-6).min(n - 1);
            let (side, stretch) = if i > 0 && i + 1 < n && (center.s[i] - s).abs() < 1e-3 {
                let before = (center.p[i] - center.p[i - 1]).truncate().normalize();
                let mean = (before + t).normalize_or(t);
                (mean, 1.0 / mean.dot(t).max(0.5))
            } else {
                (t, 1.0)
            };
            let right = (base + drift.lane(lane, s)) * stretch;
            (p - (side.perp() * right).extend(0.0), side)
        })
        .collect();
    if !forward {
        points.reverse();
    }
    // Inside a sharp bend, short segments would lead backward.
    let sign = if forward { 1.0 } else { -1.0 };
    let mut out: Vec<(DVec3, DVec2)> = Vec::with_capacity(points.len());
    let count = points.len();
    for (i, (p, side)) in points.into_iter().enumerate() {
        let back = |o: &(DVec3, DVec2)| (p - o.0).truncate().dot(o.1 + side) * sign <= 0.0;
        if i + 1 == count {
            while out.len() > 1 && out.last().is_some_and(back) {
                out.pop();
            }
        } else if out.last().is_some_and(back) {
            continue;
        }
        out.push((p, side));
    }
    let line = Line::new(out.into_iter().map(|p| p.0));
    let mut center: Vec<_> = e
        .points
        .iter()
        .map(|p| DVec3::from(p.map(f64::from)))
        .collect();
    if !forward {
        center.reverse();
    }
    let center = Line::new(center);
    // Lanes are longer or shorter than the centerline of a bend.
    let beside = |s: f64| {
        if s <= 0.0 {
            0.0
        } else if s >= center.len() - 1e-3 {
            line.len()
        } else {
            let share = s / center.len() * line.len();
            let near = (share - 30.0).max(0.0)..(share + 30.0).min(line.len());
            line.project(center.at(s).0.truncate(), near).0
        }
    };
    line.cut(beside(within.start), beside(within.end))
}

/// Meters before the end of `a`, and after the start of `b`, where a curve
/// between two lanes starts and ends, each at most `most`.
fn reach(a: &Line, b: &Line, most: [f64; 2]) -> (f64, f64) {
    let ((p, t), (q, u)) = (a.at(a.len()), b.at(0.0));
    // Across a bend, the lanes line up along the mean direction.
    let mean = (t + u).normalize_or(t);
    let aside = (q - p).truncate().perp_dot(mean).abs();
    let bend = angle(t, u).abs();
    let reach = if aside < 0.15 && bend < 0.03 {
        0.05
    } else {
        (aside * 6.0 + bend * 12.0).clamp(2.0, 55.0)
    };
    let cut = |reach: f64| (reach.min(most[0]), reach.min(most[1]));
    // Lanes which overlap at the node must not lead backward.
    let ahead = |(leave, enter): (f64, f64)| {
        let ((p, t), (q, u)) = (a.at(a.len() - leave), b.at(enter));
        (q - p).truncate().dot((t + u).normalize_or(t)) > 0.3 * (leave + enter)
    };
    let mut wider = (0..12).map(|k| cut(reach + k as f64));
    wider.find(|c| ahead(*c)).unwrap_or(cut(reach))
}

/// Joins two lanes with a curve that starts early enough to be gentle.
fn link(from: (usize, &Lane), to: (usize, &Lane), gentle: bool) -> Link {
    let (a, b) = (&from.1.line, &to.1.line);
    let (leave, enter) = if gentle {
        reach(a, b, [a.len() * 0.45, b.len() * 0.45])
    } else {
        (0.0, 0.0)
    };
    let ((p, t), (q, u)) = (a.at(a.len() - leave), b.at(enter));
    Link {
        from: from.0 as u8,
        to: to.0 as u8,
        leave,
        enter,
        line: connect(p, t, q, u),
        ends: false,
    }
}

/// Lets a link follow the lanes within the intersection, and returns whether
/// the lanes lead across.  Each lane comes with the rest up to the node.
fn follow(
    l: &mut Link,
    from: (&Line, Option<&Line>),
    to: (&Line, Option<&Line>),
    gentle: bool,
) -> bool {
    const ASIDE: f64 = 3.0;
    let join = |a: &Line, b: &Line| Line::new(a.p.iter().chain(&b.p).copied());
    let whole = from.1.map(|r| join(from.0, r));
    let a = whole.as_ref().unwrap_or(from.0);
    let whole = to.1.map(|r| join(r, to.0));
    let b = whole.as_ref().unwrap_or(to.0);
    // Where the street goes on farther to the side, no lane leads across.
    let ((p, t), (q, u)) = (a.at(a.len()), b.at(0.0));
    if (q - p).truncate().perp_dot((t + u).normalize_or(t)).abs() > ASIDE {
        return false;
    }
    // Meters of each lane within the intersection.
    let (x, y) = (a.len() - from.0.len(), b.len() - to.0.len());
    let share = if gentle { 0.45 } else { 0.0 };
    let most = [x + from.0.len() * share, y + to.0.len() * share];
    let (out, on) = reach(a, b, most);
    let ((p, t), (q, u)) = (a.at(a.len() - out), b.at(on));
    if (q - p).truncate().dot(t + u) <= 0.0 {
        return false;
    }
    let mut points = Vec::new();
    if out < x - 0.1 {
        points.extend(a.cut(a.len() - x, a.len() - out).p);
    }
    points.extend(connect(p, t, q, u).p);
    if on < y - 0.1 {
        points.extend(b.cut(on, y).p);
    }
    l.line = Line::new(points);
    (l.leave, l.enter) = ((out - x).max(0.0), (on - y).max(0.0));
    true
}

/// Meters between two ways at their closest, up to where vehicles pass each
/// other with ease.
fn room(a: &[Link], b: &[Link]) -> f64 {
    const EASY: f64 = 2.6;
    let b: Vec<&Line> = b.iter().map(|l| &l.line).collect();
    let mut least = EASY;
    for l in a {
        let n = l.line.len().ceil().max(1.0);
        for i in 0..=n as usize {
            let p = l.line.at(l.line.len() * i as f64 / n).0.truncate();
            for line in &b {
                least = least.min(line.project(p, 0.0..line.len()).1.abs());
            }
        }
    }
    least
}

/// For each lane of `to`, the lane of `from` straight behind, with the
/// distance to the side.
fn aligned(from: &Street, to: &Street) -> Vec<(usize, usize, f64)> {
    let mut out = Vec::new();
    for (i, a) in from.lanes.iter().enumerate() {
        let (p, t) = a.line.at(a.line.len());
        for (k, b) in to.lanes.iter().enumerate() {
            let (q, u) = b.line.at(0.0);
            let mean = (t + u).normalize_or(t);
            out.push((i, k, (q - p).truncate().perp_dot(mean).abs()));
        }
    }
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out
}

/// Cyclists take the bike lane or a paved shoulder, or else keep to the right
/// edge of the last lane.
fn ride(e: &RoadEdge, forward: bool) -> f64 {
    let mut across: Vec<_> = e.lanes.iter().collect();
    if !forward {
        across.reverse();
    }
    let Some(last) = across
        .iter()
        .rposition(|l| travel(l.kind) && l.forward == forward)
    else {
        return 0.0;
    };
    let half = across[last].width as f64 / 2.0;
    match across.get(last + 1) {
        Some(l) if matches!(l.kind, LaneKind::Bike | LaneKind::Shoulder) && l.width >= 1.2 => {
            -half - (l.width as f64 / 2.0).min(1.0)
        }
        _ => 0.7 - half,
    }
}

/// Links past a node which is no intersection.
fn onward(from: &Street, to: &Street) -> Vec<Link> {
    let pairs = aligned(from, to);
    let (mut used, mut reached) = (vec![false; from.lanes.len()], vec![false; to.lanes.len()]);
    let mut out = Vec::new();
    let mut add = |i: usize, k: usize| out.push(link((i, &from.lanes[i]), (k, &to.lanes[k]), true));
    for &(i, k, aside) in &pairs {
        if !used[i] && !reached[k] && aside < 3.0 {
            (used[i], reached[k]) = (true, true);
            add(i, k);
        }
    }
    // New lanes open beside a lane; the traffic comes from there.
    for &(i, k, aside) in &pairs {
        if !reached[k] && aside < 5.5 {
            reached[k] = true;
            add(i, k);
        }
    }
    dropped(from, to, &pairs, &mut out);
    out
}

/// Leads lanes which end into the nearest lane that goes on.
fn dropped(from: &Street, to: &Street, pairs: &[(usize, usize, f64)], out: &mut Vec<Link>) {
    for (i, lane) in from.lanes.iter().enumerate() {
        let near = pairs.iter().find(|p| p.0 == i && p.2 < 8.0);
        if let Some(&(_, k, _)) = near.filter(|_| out.iter().all(|l| l.from as usize != i)) {
            let l = link((i, lane), (k, &to.lanes[k]), true);
            out.push(Link { ends: true, ..l });
        }
    }
}

fn permits(entry: &Street, lane: usize, turn: Turn, through: bool) -> bool {
    let l = &entry.lanes[lane];
    let bit = match turn {
        Turn::Left => TURN_LEFT,
        Turn::Right => TURN_RIGHT,
        _ => TURN_THROUGH,
    };
    if l.turns != 0 {
        return l.turns & bit != 0;
    }
    let cars: Vec<usize> = entry.car_lanes().collect();
    let edge = match turn {
        Turn::Left => cars.first() == Some(&lane),
        Turn::Right => cars.last() == Some(&lane) || lane + 1 == entry.lanes.len(),
        _ => return true,
    };
    // At the end of a street, every lane must turn.
    edge || !through && cars.len() > 2
}

/// Links between lanes which run side by side.
fn parallel(
    entry: &Street,
    from: std::ops::Range<usize>,
    exit: &Street,
    to: std::ops::Range<usize>,
) -> Vec<Link> {
    let mut add = Vec::new();
    if from.len() == to.len() {
        add.extend(from.zip(to));
    } else {
        for (i, k, _) in aligned(entry, exit) {
            // Neither shares a lane with another link, nor crosses one.
            let fits = |&(a, b): &(usize, usize)| (a < i && b < k) || (a > i && b > k);
            if from.contains(&i) && to.contains(&k) && add.iter().all(fits) {
                add.push((i, k));
            }
        }
        add.sort_unstable();
    }
    add.into_iter()
        .map(|(i, k)| link((i, &entry.lanes[i]), (k, &exit.lanes[k]), true))
        .collect()
}

/// The streets which lead in and out along an arm.
type Ends = (Option<Arc<Street>>, Option<Arc<Street>>);

/// Gives lanes without a way on the way of the lane beside them, at best into
/// lanes of the same kind, and along the wider road.
fn stray(arm: u8, entry: &Street, streets: &[Ends], merge: bool, moves: &mut [Move]) {
    for i in entry.car_lanes() {
        let near = moves
            .iter()
            .enumerate()
            .filter(|(_, m)| m.from == arm && !m.banned)
            .flat_map(|(k, m)| {
                let exit = streets[m.to as usize].1.as_ref();
                m.links.iter().map(move |l| {
                    let lanes = exit.map_or(&[][..], |e| &e.lanes);
                    let same =
                        lanes.get(l.to as usize).map(|o| o.kind) == Some(entry.lanes[i].kind);
                    let away = l.from.abs_diff(i as u8);
                    (away, !same, usize::MAX - lanes.len(), k, l.to)
                })
            })
            .min();
        let Some((.., k, to)) = near.filter(|n| n.0 > 0) else {
            continue;
        };
        if let Some(exit) = &streets[moves[k].to as usize].1 {
            let to = to as usize;
            let l = link((i, &entry.lanes[i]), (to, &exit.lanes[to]), merge);
            moves[k].links.push(Link { ends: true, ..l });
            moves[k].links.sort_by_key(|l| l.from);
        }
    }
}

fn links(entry: &Street, exit: &Street, turn: Turn, through: bool, gentle: bool) -> Vec<Link> {
    let busway = exit.class == RoadClass::Busway;
    if turn == Turn::Through {
        let asides = aligned(entry, exit);
        let aside = |i, k| {
            let pair = asides.iter().find(|p| (p.0, p.1) == (i, k));
            pair.map_or(f64::MAX, |p| p.2)
        };
        let mut out = Vec::new();
        for bus in [false, true] {
            let kind = |l: &Lane| busway || (l.kind == LaneKind::Bus) == bus;
            let from: Vec<usize> = (0..entry.lanes.len())
                .filter(|&i| (entry.lanes[i].kind == LaneKind::Bus) == bus)
                .filter(|&i| permits(entry, i, turn, through))
                .collect();
            let to: Vec<usize> = (0..exit.lanes.len())
                .filter(|&k| kind(&exit.lanes[k]))
                .collect();
            // Lanes keep their order: of the ways to line up as many as
            // possible, the straightest.
            let (n, m) = (from.len(), to.len());
            let line_up = |skip: usize| {
                let (a, b) = if n > m { (skip, 0) } else { (0, skip) };
                from.iter().skip(a).copied().zip(to.iter().skip(b).copied())
            };
            let total = |skip: usize| line_up(skip).map(|(i, k)| aside(i, k)).sum::<f64>();
            let best = (0..=n.abs_diff(m)).min_by(|a, b| total(*a).total_cmp(&total(*b)));
            let pairs = line_up(best.unwrap_or(0)).filter(|&(i, k)| aside(i, k) <= 9.0);
            out.extend(pairs.map(|(i, k)| link((i, &entry.lanes[i]), (k, &exit.lanes[k]), gentle)));
        }
        if out.is_empty()
            && let Some(&(i, k, _)) = asides.first()
        {
            out.push(link((i, &entry.lanes[i]), (k, &exit.lanes[k]), gentle));
        }
        out.sort_by_key(|l| l.from);
        return out;
    }
    let mut from: Vec<usize> = (0..entry.lanes.len())
        .filter(|&i| permits(entry, i, turn, through))
        .collect();
    let mut to: Vec<usize> = if busway {
        (0..exit.lanes.len()).collect()
    } else {
        exit.car_lanes().collect()
    };
    if turn == Turn::Right {
        from.reverse();
        to.reverse();
    }
    let mut out: Vec<Link> = from
        .into_iter()
        .zip(to)
        .map(|(i, k)| link((i, &entry.lanes[i]), (k, &exit.lanes[k]), false))
        .collect();
    out.sort_by_key(|l| l.from);
    out
}
