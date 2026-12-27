//! Road edges as strips of pavement, and lanes that stay continuous where one
//! edge continues as another.

use std::borrow::Cow;
use std::sync::Arc;

use glam::DVec2;
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::*;

/// Where an edge's end leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// Dead end, or a junction on the same sheet.
    Open,
    Bridge,
    Tunnel,
}

/// Pavement of one edge.  Positions are relative to the tile.
#[derive(Clone, Debug)]
pub struct Ribbon {
    pub edge: u32,
    pub p: Vec<DVec2>,
    pub z: Vec<f64>,
    pub s: Vec<f64>,
    /// Unit left normals.
    pub n: Vec<DVec2>,
    /// Meters from `p` to the pavement's edges.
    pub half: Vec<f64>,
    /// Meters by which `p` lies to the right of the centerline.
    pub aside: Vec<f64>,
    /// Cross slope in a curve, positive where the left side is higher.
    pub bank: Vec<f64>,
    pub trench: Vec<bool>,
    pub caps: [Cap; 2],
    /// Ends where the road enters or leaves a bridge or tunnel.
    pub mouths: [bool; 2],
    /// Meters from each end which shape the ground.
    pub reach: [f64; 2],
    pub rank: u8,
    pub link: bool,
    pub curbed: bool,
    pub minor: bool,
    pub one_way: bool,
    /// Drains to the right instead of to both sides.
    pub planar: bool,
}

pub fn drivable(c: RoadClass) -> bool {
    c <= RoadClass::Busway
}

/// Driveways, alleys, and parking aisles: these meet a street at its curb.
pub fn minor(c: RoadClass) -> bool {
    matches!(
        c,
        RoadClass::Service | RoadClass::Alley | RoadClass::ParkingAisle
    )
}

pub fn street(c: RoadClass) -> bool {
    drivable(c) && !minor(c)
}

/// Asphalt outside the edge line where a road has neither curb nor shoulder.
pub const VERGE: f64 = 0.45;

/// Whether a shoulder ends the pavement.  Those between lanes are painted
/// buffers, and narrow ones are the gutters of curbs.
fn shouldered(e: &RoadEdge) -> bool {
    const GUTTER: f32 = 1.4;
    let ends = [e.lanes.first(), e.lanes.last()];
    ends.iter()
        .flatten()
        .any(|l| l.kind == LaneKind::Shoulder && l.width > GUTTER)
}

/// `built_up` is true where streets meet often.
pub(super) fn curbed(e: &RoadEdge, built_up: bool) -> bool {
    match e.class {
        RoadClass::Motorway => false,
        // 16th Street's buses share a flush pavement with people on foot.
        RoadClass::Busway => e.surface != Surface::Pavers,
        c if minor(c) => false,
        _ if matches!(e.surface, Surface::Gravel | Surface::Dirt) => false,
        // Highways without a walk have shoulders instead of curbs.
        _ => e.curb.unwrap_or(
            e.sidewalk_left
                || e.sidewalk_right
                || built_up && e.speed_limit < 22.5 && !shouldered(e),
        ),
    }
}

fn rank(e: &RoadEdge) -> u8 {
    e.class as u8 * 2 + u8::from(e.link)
}

/// The one street edge that carries on past `node`, when no other street meets
/// there.
pub fn continuation(g: &RoadGraph, edge: EdgeIx, node: NodeIx) -> Option<EdgeIx> {
    let mut other = None;
    for &e in &g.nodes[node.ix()].edges {
        if e != edge && street(g.edges[e.ix()].class) {
            if other.is_some() {
                return None;
            }
            other = Some(e);
        }
    }
    other.filter(|_| street(g.edges[edge.ix()].class))
}

/// The street edge that goes straight on past `node`, across other streets.
fn straight(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<EdgeIx> {
    // Meters which show where a street leads.
    const LOOK: f64 = 25.0;
    let best = |ix: EdgeIx| {
        let e = &g.edges[ix.ix()];
        let toward = away(e, node, LOOK).normalize_or_zero();
        let arrives = |o: &RoadEdge, arrives: bool| {
            let mut lanes = o.lanes.iter().filter(|l| travel(l.kind));
            lanes.any(|l| (l.forward == (o.to == node)) == arrives)
        };
        let fits = |o: &RoadEdge| {
            street(o.class)
                && o.class != RoadClass::Busway
                && o.link == e.link
                && o.from != o.to
                && spread(o).is_some() == spread(e).is_some()
                && [true, false]
                    .iter()
                    .any(|&a| arrives(e, a) && arrives(o, !a))
        };
        let others = g.nodes[node.ix()].edges.iter().filter(|&&o| o != ix);
        others
            .filter(|o| fits(&g.edges[o.ix()]))
            .map(|&o| {
                let other = &g.edges[o.ix()];
                let ahead = -away(other, node, LOOK).normalize_or_zero().dot(toward);
                (o, ahead, if other.name == e.name { 0.5 } else { 0.0 })
            })
            .filter(|o| o.1 > STRAIGHT)
            .max_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)))
            .map(|o| o.0)
    };
    let e = &g.edges[ix.ix()];
    if e.class == RoadClass::Busway {
        return None;
    }
    best(ix).filter(|&o| {
        best(o) == Some(ix) && parting(g, o, node).is_none() && branch(g, o, node).is_none()
    })
}

/// Cosine of the turn at which a street still goes straight on.
pub const STRAIGHT: f64 = 0.85;

/// The edge whose lanes those of `ix` meet at `node`.
pub fn partner(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<EdgeIx> {
    parting(g, ix, node)
        .map(|p| p.0)
        .or_else(|| continuation(g, ix, node))
        .or_else(|| onward(g, ix, node))
        .or_else(|| straight(g, ix, node))
}

/// Where two one-way roads cross against each other, e.g., where the halves of a
/// street change sides at a diverging diamond interchange: the road of the other
/// way before and after `node`.
pub fn against(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<[EdgeIx; 2]> {
    const LOOK: f64 = 25.0;
    let on = straight(g, ix, node)?;
    let one_way = |e: &RoadEdge| e.lanes.iter().all(|l| l.forward);
    let all = g.nodes[node.ix()].edges.iter().copied();
    let streets: Vec<EdgeIx> = all.filter(|e| street(g.edges[e.ix()].class)).collect();
    let mut others = streets.iter().copied().filter(|&e| e != ix && e != on);
    let (a, b) = (others.next()?, others.next()?);
    if others.next().is_some()
        || straight(g, a, node) != Some(b)
        || !streets.iter().all(|e| one_way(&g.edges[e.ix()]))
    {
        return None;
    }
    let [before, after] = if g.edges[a.ix()].to == node {
        [a, b]
    } else {
        [b, a]
    };
    let mine = if g.edges[ix.ix()].to == node { ix } else { on };
    let from = |e: EdgeIx| away(&g.edges[e.ix()], node, LOOK).normalize_or_zero();
    (from(mine).dot(from(before)) < -0.5).then_some([before, after])
}

/// Whether the halves of a street change sides at a junction.
pub fn crossover(g: &RoadGraph, j: &Junction) -> bool {
    j.nodes.iter().any(|&n| {
        let edges = g.nodes[n.ix()].edges.iter();
        let mut streets = edges.filter(|e| street(g.edges[e.ix()].class));
        streets.any(|&e| against(g, e, n).is_some())
    })
}

/// Where an edge leads within `far` meters of `node`.
pub fn away(e: &RoadEdge, node: NodeIx, far: f64) -> DVec2 {
    let mut p: Vec<DVec2> = e.points.iter().map(|&p| xy(p)).collect();
    if e.from != node {
        p.reverse();
    }
    let mut left = far;
    for w in p.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left {
            return w[0].lerp(w[1], left / d.max(1e-6)) - p[0];
        }
        left -= d;
    }
    p[p.len() - 1] - p[0]
}

/// Whether a half of a divided street joins an undivided part of the same street
/// at `node`.
pub fn parts(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> bool {
    parting(g, ix, node).is_some()
}

/// Where a half of a divided street joins an undivided part of the same
/// street: that part, and the meters to the right of travel between the two.
fn parting(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<(EdgeIx, f64)> {
    let e = &g.edges[ix.ix()];
    let travels = |e: &RoadEdge, forward: bool| {
        e.lanes
            .iter()
            .any(|l| travel(l.kind) && l.forward == forward)
    };
    // Whether traffic arrives at the node, and leaves the node.
    let flows = |e: &RoadEdge| {
        let ends = e.to == node;
        (travels(e, ends), travels(e, !ends))
    };
    // Halves may leave the node far to the side for a few meters, e.g., where a
    // side street comes soon.
    let along = |ix: EdgeIx| {
        const LOOK: f64 = 12.0;
        let e = &g.edges[ix.ix()];
        let mut way = away(e, node, LOOK);
        let left = LOOK - length(e);
        let far = if e.from == node { e.to } else { e.from };
        if let Some(next) = continuation(g, ix, far).filter(|_| left > 0.0) {
            way += away(&g.edges[next.ix()], far, left);
        }
        way.normalize_or_zero()
    };
    let mine = flows(e);
    if e.link || mine.0 == mine.1 {
        return None;
    }
    let others = || {
        let all = g.nodes[node.ix()].edges.iter().filter(move |&&o| o != ix);
        all.map(move |&at| (at, &g.edges[at.ix()]))
            .filter(|(_, o)| street(o.class) && !o.link && o.from != o.to)
    };
    let find = |same: &dyn Fn(&RoadEdge) -> bool| {
        let (mut whole, mut half) = (None, None);
        for (at, o) in others().filter(|(_, o)| same(o)) {
            let slot = match flows(o) {
                (true, true) => &mut whole,
                f if f == (mine.1, mine.0) => &mut half,
                _ => return None,
            };
            if slot.replace(at).is_some() {
                return None;
            }
        }
        let fits = |&(whole, half): &(EdgeIx, EdgeIx)| {
            along(whole).dot(along(ix)) <= -0.25 && along(half).dot(along(ix)) >= 0.1
        };
        whole.zip(half).filter(fits)
    };
    // The names may differ where no other street meets the three, and pieces
    // inside a crossing may have no name.
    let alone = others().count() == 2 && others().all(|(_, o)| o.class == e.class);
    let (at, _) = find(&|o| e.name.is_some() && o.name == e.name)
        .or_else(|| find(&|o| alone || o.name == e.name || e.name.is_none() || o.name.is_none()))?;
    let whole = &g.edges[at.ix()];
    let same = pairs(e, whole, node, true, None);
    let flip = turned(e, whole, node);
    let by = same
        .iter()
        .map(|&(i, j)| seen(whole, j, node, flip) - e.lane_offset(i) as f64);
    let aside = by.sum::<f64>() / same.len().max(1) as f64;
    Some((at, aside.abs()))
}

pub fn length(e: &RoadEdge) -> f64 {
    e.points
        .windows(2)
        .map(|w| xy(w[0]).distance(xy(w[1])))
        .sum()
}

pub fn xy(p: [f32; 3]) -> DVec2 {
    DVec2::new(p[0] as f64, p[1] as f64)
}

pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Meters over which the lanes of a road of length `len` move aside.  At
/// speed, even a small shift takes a long way.
pub fn taper(aside: f64, e: &RoadEdge, len: f64) -> f64 {
    /// Sideways acceleration on fast roads, in meters per second squared.
    const GENTLE: f64 = 1.0;
    let far = if fast(e) {
        (e.speed_limit as f64 * (6.0 * aside / GENTLE).sqrt()).min(160.0)
    } else {
        (aside * 14.0).min(45.0)
    };
    far.max(8.0).min(len * 0.5)
}

/// Whether vehicles drive along a lane.
pub fn travel(k: LaneKind) -> bool {
    matches!(k, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Speed limit above which lanes move aside only gently, 30 mph.
pub const FAST: f32 = 13.0;

fn fast(e: &RoadEdge) -> bool {
    e.speed_limit > FAST
}

/// The one road which carries a freeway on past a node, ramps aside.
pub fn onward(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<EdgeIx> {
    let main = |e: &RoadEdge| fast(e) && !e.link && e.lanes.iter().all(|l| l.forward);
    let e = &g.edges[ix.ix()];
    if !main(e) {
        return None;
    }
    let others = g.nodes[node.ix()].edges.iter().filter(|&&o| o != ix);
    let mut on = None;
    for &o in others.filter(|o| street(g.edges[o.ix()].class)) {
        let other = &g.edges[o.ix()];
        if other.link {
            continue;
        }
        let goes_on = (other.from == node) != (e.from == node);
        if !main(other) || other.class != e.class || !goes_on || on.replace(o).is_some() {
            return None;
        }
    }
    on
}

/// Where two roads of a freeway part or join, meters by which each lane of one
/// of them shifts to meet the lanes of the undivided part.
fn branch(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<Vec<f64>> {
    /// Meters from the node where one road lies clearly beside the other.
    const LOOK: f64 = 60.0;
    let main = |e: &RoadEdge| fast(e) && !e.link && e.lanes.iter().all(|l| l.forward);
    let e = &g.edges[ix.ix()];
    let (mut whole, mut beside) = (None, None);
    for &o in g.nodes[node.ix()].edges.iter().filter(|&&o| o != ix) {
        let o = &g.edges[o.ix()];
        if !street(o.class) || o.link {
            continue;
        }
        if !main(o) || o.from == o.to {
            return None;
        }
        let goes_on = (o.from == node) != (e.from == node);
        let slot = if goes_on { &mut whole } else { &mut beside };
        if slot.replace(o).is_some() {
            return None;
        }
    }
    let (whole, beside) = (whole?, beside.filter(|_| main(e))?);
    let far = LOOK.min(length(e)).min(length(beside));
    // Seen from the node, where arriving roads have their left side right.
    let turned = away(beside, node, far).perp_dot(away(e, node, far));
    let is_left = (turned > 0.0) == (e.from == node);
    let lanes = |e: &RoadEdge| -> Vec<usize> {
        (0..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind))
            .collect()
    };
    let (mine, all) = (lanes(e), lanes(whole));
    if mine.is_empty() || all.len() < mine.len() {
        return None;
    }
    let first = if is_left { 0 } else { all.len() - mine.len() };
    let by: Vec<f64> = mine
        .iter()
        .zip(&all[first..])
        .map(|(&i, &j)| seen(whole, j, node, false) - e.lane_offset(i) as f64)
        .collect();
    let nearest = |i: usize| (0..mine.len()).min_by_key(|&k| mine[k].abs_diff(i));
    let shift = (0..e.lanes.len()).map(|i| nearest(i).map_or(0.0, |k| by[k]));
    Some(shift.collect())
}

#[derive(Clone, Debug)]
struct Taper {
    len: f64,
    /// Meters over which the pavement widens, unless the lanes need more.
    flare: f64,
    /// Half width of the lanes at the end of the edge.
    half: f64,
    /// Of each lane, at the end of the edge.
    shift: Vec<f64>,
}

impl Taper {
    /// How much of a change over `len` meters is done `d` meters from the end.
    fn part(&self, d: f64, len: f64) -> f64 {
        smooth(1.0 - d / len)
    }
}

/// Meters over which the lanes beside a platform swing out and back.
pub const SWING: f64 = 22.0;

/// Share of the strip's width that lies between the bus lane and the lanes for
/// cars, `d` meters from the nearer end of the strip.
pub fn opened(d: f64) -> f64 {
    smooth(d / SWING)
}

/// Width of a platform between the bus lane at the left edge and the lanes for
/// cars.
pub fn platform(e: &RoadEdge) -> Option<f64> {
    match &e.lanes[..] {
        [bus, p, ..] if bus.kind == LaneKind::Bus && p.kind == LaneKind::Median => {
            Some(p.width as f64)
        }
        _ => None,
    }
}

/// Width between the bus lane at the left edge and the lanes for cars, along a
/// platform or past the end of one.
pub fn spread(e: &RoadEdge) -> Option<f64> {
    match &e.lanes[..] {
        [bus, p, _, ..]
            if e.traced.is_none()
                && bus.kind == LaneKind::Bus
                && matches!(p.kind, LaneKind::Median | LaneKind::Shoulder) =>
        {
            Some(p.width as f64)
        }
        _ => None,
    }
}

/// The edge on which the strip of [`spread`] runs on past `node`.
pub fn strip_on(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> Option<EdgeIx> {
    let ahead = g.edges[ix.ix()].to == node;
    let mut edges = g.nodes[node.ix()].edges.iter().copied();
    edges.find(|&o| {
        let e = &g.edges[o.ix()];
        o != ix && (if ahead { e.from } else { e.to }) == node && spread(e).is_some()
    })
}

/// Meters of the strip past `node`, as far as they matter to the lanes.
fn strip_beyond(g: &RoadGraph, ix: EdgeIx, node: NodeIx) -> f64 {
    let (mut at, mut node, mut run) = (ix, node, 0.0);
    while run < SWING {
        let Some(next) = strip_on(g, at, node).filter(|&n| n != ix) else {
            break;
        };
        let e = &g.edges[next.ix()];
        run += length(e).max(0.1);
        node = if e.from == node { e.to } else { e.from };
        at = next;
    }
    run
}

/// The edge without the strip.
fn closed(e: &RoadEdge) -> Cow<'_, RoadEdge> {
    if spread(e).is_none() {
        return Cow::Borrowed(e);
    }
    let mut e = e.clone();
    e.lanes.remove(1);
    Cow::Owned(e)
}

/// The strip beside a bus lane, along one edge.
#[derive(Clone, Debug)]
struct Strip {
    width: f64,
    /// Meters of the strip past each end of the edge.
    beyond: [f64; 2],
}

/// Lateral drift of an edge's lanes toward each end, to meet the lanes of a
/// wider continuation, or to close around the ends of a platform.
#[derive(Clone, Debug, Default)]
pub struct Drift {
    ends: [Option<Taper>; 2],
    strip: Option<Strip>,
    len: f64,
    pub curbed: bool,
    /// Ends where the road goes on without banking.
    level: [bool; 2],
    /// Asphalt beyond the lanes, in the middle and at both ends.
    verge: Option<[f64; 3]>,
    /// Traced lanes, which follow the photos alone.
    traced: Option<Arc<Traced>>,
    /// `RoadEdge::lane_offset` of each lane, where traced.
    flat: Vec<f64>,
}

/// Roads that end at the outer lanes, but for a strip of asphalt.
fn verged(e: &RoadEdge, curbed: bool) -> bool {
    !curbed
        && street(e.class)
        && !matches!(e.class, RoadClass::Motorway | RoadClass::Busway)
        && !matches!(e.surface, Surface::Gravel | Surface::Dirt)
        && !shouldered(e)
}

impl Drift {
    /// Adds the curbs, or the asphalt beside the lanes.
    pub(super) fn with_curbs(mut self, g: &RoadGraph, ix: EdgeIx, curbs: &[bool]) -> Self {
        let e = &g.edges[ix.ix()];
        self.curbed = curbs[ix.ix()];
        self.level = [e.from, e.to].map(|node| {
            continuation(g, ix, node).is_some_and(|n| !banks(&g.edges[n.ix()], curbs[n.ix()]))
        });
        self.verge = verged(e, self.curbed).then(|| {
            let end = |node| {
                let lost = continuation(g, ix, node)
                    .is_some_and(|n| !verged(&g.edges[n.ix()], curbs[n.ix()]));
                if lost { 0.0 } else { VERGE }
            };
            [VERGE, end(e.from), end(e.to)]
        });
        self
    }

    /// Lanes alone; see [`SurfaceBuilder::drift`] for the pavement.
    ///
    /// [`SurfaceBuilder::drift`]: super::SurfaceBuilder::drift
    pub fn new(g: &RoadGraph, ix: EdgeIx) -> Self {
        let e = &g.edges[ix.ix()];
        let len = length(e);
        if let Some(traced) = &e.traced {
            let flat = |i| e.lane_offset(i) as f64;
            return Self {
                len,
                traced: Some(traced.clone()),
                flat: (0..e.lanes.len()).map(flat).collect(),
                ..Self::default()
            };
        }

        // The strip beside a platform opens on top of the rest.
        let own = closed(e);
        let end = |node: NodeIx| {
            if let Some((_, aside)) = parting(g, ix, node) {
                let forward = e.lanes.iter().any(|l| l.forward);
                return Some(Taper {
                    len: (aside * 10.0).clamp(8.0, 45.0).min(len),
                    flare: len,
                    half: own.width() as f64 / 2.0 + aside,
                    shift: vec![if forward { aside } else { -aside }; e.lanes.len()],
                });
            }
            if let Some(shift) = branch(g, ix, node) {
                let aside = shift.iter().fold(0.0, |a: f64, s| a.max(s.abs()));
                return Some(Taper {
                    len: taper(aside, e, len),
                    flare: len,
                    half: own.width() as f64 / 2.0 + aside,
                    shift,
                });
            }
            let next = partner(g, ix, node);
            let slip = next.and_then(|n| slip(g, [ix, n], node));
            let first = next.is_some_and(|n| ix.0 < n.0);
            let next = closed(&g.edges[next?.ix()]);
            let (wa, wb) = (own.width() as f64, broad(&next, node));
            // The road beyond a left-turn lane which ends here meets the lanes
            // beside, and otherwise the narrower road meets the wider one.
            let moves = match (holds(&own, &next, node), holds(&next, &own, node)) {
                (true, false) => next.traced.is_some(),
                (false, true) => true,
                // Traced lanes stay.
                _ if next.traced.is_some() => true,
                _ => wb > wa + 0.02 || (wb - wa).abs() <= 0.02 && first,
            };
            if !moves {
                return None;
            }
            let mut shift = matched(&own, &next, node, slip);
            let aside = shift.iter().fold((wb - wa) / 2.0, |a, s| a.max(s.abs()));
            if spread(e).is_some() {
                shift.insert(1, shift[0]);
            }
            (aside > 0.01).then(|| Taper {
                len: taper(aside, e, len * 2.0),
                flare: taper(aside, e, len),
                half: wa.max(wb) / 2.0,
                shift,
            })
        };
        if !street(e.class) || e.from == e.to {
            return Self {
                ends: [None, None],
                len,
                ..Self::default()
            };
        }
        Self {
            ends: [end(e.from), end(e.to)],
            strip: spread(e).map(|width| Strip {
                width,
                beyond: [e.from, e.to].map(|n| strip_beyond(g, ix, n)),
            }),
            len,
            ..Self::default()
        }
    }

    /// Meters by which the lanes on each side of the strip still have to part
    /// from the strip's middle at `s`.
    fn shut(&self, s: f64) -> f64 {
        self.strip.as_ref().map_or(0.0, |strip| {
            let d = (strip.beyond[0] + s).min(strip.beyond[1] + self.len - s);
            strip.width / 2.0 * (1.0 - opened(d))
        })
    }

    /// Keeps the drift only toward the marked ends.
    pub fn toward(mut self, ends: [bool; 2]) -> Self {
        for (end, keep) in self.ends.iter_mut().zip(ends) {
            end.take_if(|_| !keep);
        }
        self
    }

    /// Greatest half width at the ends, when the lanes taper at all.
    pub fn widest(&self) -> Option<f64> {
        if let Some(t) = &self.traced {
            let all = t.borders.iter().map(|b| f64::from(b.abs()));
            return all.reduce(f64::max);
        }
        let strip = self.strip.as_ref().map(|s| s.width / 2.0);
        let ends = self.ends.iter().flatten().map(|e| e.half);
        let ends = ends.reduce(f64::max);
        ends.map(|half| half + strip.unwrap_or(0.0)).or(strip)
    }

    pub fn half(&self, e: &RoadEdge, s: f64) -> f64 {
        if let Some(t) = &self.traced {
            let out = t.border(t.paint.len() - 1, s).max(-t.border(0, s));
            return out + self.verge(s);
        }
        let strip = self.strip.as_ref().map_or(0.0, |s| s.width / 2.0);
        let own = e.width() as f64 / 2.0 - strip;
        let more = |(d, e): (f64, &Option<Taper>)| {
            let e = e.as_ref()?;
            let out = e.shift.last()?.max(-*e.shift.first()?);
            let edge = (e.half - own) * e.part(d, e.len.min(e.flare));
            Some(edge.max(out * e.part(d, e.len)))
        };
        let ends = [s, self.len - s].into_iter().zip(&self.ends);
        own + strip - self.shut(s) + ends.filter_map(more).sum::<f64>() + self.verge(s)
    }

    /// Meters from the centerline to the edge of the pavement on the left and on
    /// the right, of which [`Drift::half`] is the greater.
    pub fn reach(&self, e: &RoadEdge, s: f64) -> [f64; 2] {
        let half = self.half(e, s);
        let sides = if let Some(t) = &self.traced {
            let verge = self.verge(s);
            [-t.border(0, s), t.border(t.paint.len() - 1, s)].map(|x| x + verge)
        } else {
            let strip = self.strip.as_ref().map_or(0.0, |s| s.width / 2.0);
            let own = e.width() as f64 / 2.0 - strip;
            let mut out = [own + strip - self.shut(s) + self.verge(s); 2];
            for (d, end) in [s, self.len - s].into_iter().zip(&self.ends) {
                let Some(t) = end else { continue };
                let (Some(first), Some(last)) = (t.shift.first(), t.shift.last()) else {
                    continue;
                };
                let edge = (t.half - own) * t.part(d, t.len.min(t.flare));
                for (out, by) in out.iter_mut().zip([-first, *last]) {
                    *out += edge.max(by * t.part(d, t.len));
                }
            }
            out
        };
        sides.map(|x| x.clamp(0.0, half.max(0.0)))
    }

    /// Asphalt between the outer lane and the pavement's edge.
    pub fn verge(&self, s: f64) -> f64 {
        let Some([middle, from, to]) = self.verge else {
            return 0.0;
        };
        let toward = |end: f64, d: f64| middle + (end - middle) * smooth(1.0 - d / 20.0);
        toward(from, s).min(toward(to, self.len - s))
    }

    /// Meters to add to `RoadEdge::lane_offset(lane)` at `s` along the edge.
    pub fn lane(&self, lane: usize, s: f64) -> f64 {
        if let Some(t) = &self.traced {
            return (t.border(lane, s) + t.border(lane + 1, s)) / 2.0 - self.flat[lane];
        }
        let shut = match lane {
            0 => self.shut(s),
            1 if self.strip.is_some() => 0.0,
            _ => -self.shut(s),
        };
        shut + self.parts(s).map(|(t, e)| e.shift[lane] * t).sum::<f64>()
    }

    /// Meters from the centerline to a lane's left and right borders, positive to
    /// the right.
    pub fn sides(&self, e: &RoadEdge, lane: usize, s: f64) -> (f64, f64) {
        if let Some(t) = &self.traced {
            return (t.border(lane, s), t.border(lane + 1, s));
        }
        let center = e.lane_offset(lane) as f64 + self.lane(lane, s);
        let half = e.lanes[lane].width as f64 / 2.0;
        (center - half, center + half)
    }

    /// Whether traced borders may bend between two places along the edge.
    fn bends(&self, a: f64, b: f64) -> bool {
        let inside = |t: &Arc<Traced>| t.s.iter().any(|&s| (a..b).contains(&f64::from(s)));
        self.traced.as_ref().is_some_and(inside)
    }

    fn parts(&self, s: f64) -> impl Iterator<Item = (f64, &Taper)> {
        [s, self.len - s]
            .into_iter()
            .zip(&self.ends)
            .filter_map(|(d, e)| e.as_ref().map(|e| (e.part(d, e.len), e)))
    }
}

/// Whether two edges which meet at `node` point against each other.
pub fn turned(a: &RoadEdge, b: &RoadEdge, node: NodeIx) -> bool {
    (a.to == node) == (b.to == node)
}

/// Where a lane meets `node`, seen along an edge which runs the other way if
/// `flip`.
fn seen(e: &RoadEdge, lane: usize, node: NodeIx, flip: bool) -> f64 {
    let o = match &e.traced {
        Some(t) => {
            let s = if e.from == node { 0.0 } else { f64::INFINITY };
            (t.border(lane, s) + t.border(lane + 1, s)) / 2.0
        }
        None => e.lane_offset(lane) as f64,
    };
    if flip { -o } else { o }
}

/// Width of the pavement where an edge meets `node`.
fn broad(e: &RoadEdge, node: NodeIx) -> f64 {
    let Some(t) = &e.traced else {
        return e.width() as f64;
    };
    let s = if e.from == node { 0.0 } else { f64::INFINITY };
    2.0 * t.border(t.paint.len() - 1, s).max(-t.border(0, s))
}

/// Whether one direction of a street has a bus lane on the left.
fn bus_by_median(e: &RoadEdge) -> bool {
    let beside = |l: &&Lane| !matches!(l.kind, LaneKind::Median | LaneKind::Shoulder);
    let mut lanes = e.lanes.iter().filter(beside);
    e.lanes.iter().all(|l| l.forward)
        && e.lanes.first().is_some_and(|l| l.kind == LaneKind::Bus)
        && lanes.nth(1).is_some_and(|l| l.kind == LaneKind::Drive)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The side on which a slip lane adds a lane to a one-way street at `node`, or
/// takes one along.
pub fn slip(g: &RoadGraph, street: [EdgeIx; 2], node: NodeIx) -> Option<Side> {
    const LOOK: f64 = 25.0;
    let [a, b] = street.map(|e| &g.edges[e.ix()]);
    let lanes = |e: &RoadEdge| e.lanes.iter().filter(|l| travel(l.kind)).count();
    let one_way = |e: &RoadEdge| {
        !e.link && e.class != RoadClass::Motorway && e.lanes.iter().all(|l| l.forward)
    };
    let (before, after) = if a.to == node { (a, b) } else { (b, a) };
    if !one_way(a) || !one_way(b) || before.to != node || after.from != node {
        return None;
    }
    let others = g.nodes[node.ix()].edges.iter();
    let mut others = others
        .filter(|e| !street.contains(e))
        .map(|e| &g.edges[e.ix()])
        .filter(|e| self::street(e.class));
    let link = others.next().filter(|e| e.link)?;
    let joins = link.to == node;
    let more = if joins {
        lanes(after).checked_sub(lanes(before))
    } else {
        lanes(before).checked_sub(lanes(after))
    };
    if others.next().is_some() || !(1..=lanes(link)).contains(&more?) {
        return None;
    }
    let beside = if joins { before } else { after };
    let turned = away(beside, node, LOOK).perp_dot(away(link, node, LOOK));
    let left = (turned > 0.0) != joins;
    Some(if left { Side::Left } else { Side::Right })
}

/// Whether vehicles may only turn from a lane.
fn pocket(l: &Lane) -> bool {
    l.arrows() != 0 && l.turns & TURN_THROUGH == 0
}

/// Whether a turn lane stops short of the next road, whose lanes `onward` go the
/// same way.
fn ends(l: &Lane, next: &RoadEdge, onward: bool) -> bool {
    let mut there = next.lanes.iter().filter(|m| m.forward == onward);
    pocket(l) && !there.any(|m| pocket(m) && m.arrows() == l.arrows())
}

/// Whether a left-turn lane of `a` ends at `node`, where `b` goes on.  The lanes
/// beside keep clear of the turn lane up to there.
fn holds(a: &RoadEdge, b: &RoadEdge, node: NodeIx) -> bool {
    let forward = a.to == node;
    let onward = forward != turned(a, b, node);
    let lanes = || {
        let all = a.lanes.iter();
        all.filter(|l| travel(l.kind) && l.forward == forward)
    };
    let left = |l: &&Lane| l.turns & TURN_LEFT != 0 && ends(l, b, onward);
    !bus_by_median(a) && lanes().any(|l| left(&l)) && !lanes().all(|l| ends(l, b, onward))
}

/// Lanes of `a` and `b` which carry each other on past `node`.  Traffic both
/// ways would move aside together, so one shift has to suit both.  Where one of
/// them is a half of a divided street which `parts` from the other one, lanes
/// which the undivided part lacks end at the curb, away from oncoming traffic.
/// A lane which only one of them has lies where the slip lane is.
pub fn pairs(
    a: &RoadEdge,
    b: &RoadEdge,
    node: NodeIx,
    parts: bool,
    slip: Option<Side>,
) -> Vec<(usize, usize)> {
    /// Meters of shift which the wrong side costs.  Turn arrows cost more.
    const ASTRAY: f64 = 5.0;
    let flip = turned(a, b, node);
    let a_is_half = a.lanes.iter().filter(|l| travel(l.kind)).all(|l| l.forward);
    // Such a bus lane runs on past turn lanes which open beside it.
    let by_median = !flip && bus_by_median(a) && bus_by_median(b);
    let ahead = |(e, forward): (&RoadEdge, bool), (next, onward): (&RoadEdge, bool)| {
        let all = (usize::from(by_median)..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == forward);
        let arrives = forward == (e.to == node);
        let leaves = |i: &usize| arrives && ends(&e.lanes[*i], next, onward);
        let (turning, on): (Vec<usize>, Vec<usize>) = all.partition(leaves);
        if on.is_empty() { turning } else { on }
    };
    type Pairs = Vec<(usize, usize)>;
    // For traffic each way, the ways to lay one row of lanes along the other.
    let ways: Vec<Vec<(f64, Pairs)>> = [true, false]
        .into_iter()
        .filter_map(|forward| {
            let (from, onto) = ((a, forward), (b, forward != flip));
            let (p, mut q) = (ahead(from, onto), ahead(onto, from));
            if flip {
                q.reverse();
            }
            let more = p.len().abs_diff(q.len());
            let lay = |k: usize| -> (f64, Pairs) {
                let astray = match slip {
                    Some(Side::Left) => k < more,
                    Some(Side::Right) => k > 0,
                    None => false,
                };
                let (i, j) = if p.len() < q.len() { (0, k) } else { (k, 0) };
                let (p, q) = (p[i..].iter().copied(), q[j..].iter().copied());
                (if astray { ASTRAY } else { 0.0 }, p.zip(q).collect())
            };
            let ends_at_curb = parts && (p.len() > q.len()) == a_is_half;
            let starts = match (ends_at_curb, forward) {
                (true, true) => 0..=0,
                (true, false) => more..=more,
                (false, _) => 0..=more,
            };
            (!p.is_empty() && !q.is_empty()).then(|| starts.map(lay).collect())
        })
        .collect();
    let aside = |&(i, j): &(usize, usize)| seen(b, j, node, flip) - a.lane_offset(i) as f64;
    let cost = |by: f64, p: &Pairs| {
        let each = p.iter().map(|x| {
            // Express lanes and turn pockets open beside the others.
            let (l, m) = (&a.lanes[x.0], &b.lanes[x.1]);
            let other = l.kind != m.kind || pocket(l) != pocket(m);
            (aside(x) - by).abs() + if other { 10.0 } else { 0.0 }
        });
        each.sum::<f64>() / p.len() as f64
    };
    let mut shifts: Vec<f64> = {
        let all = ways.iter().flatten().flat_map(|w| &w.1);
        all.map(aside).collect()
    };
    shifts.sort_by(|x, y| x.abs().total_cmp(&y.abs()));
    if by_median {
        shifts = vec![aside(&(0, 0))];
    }
    let fit = |by: f64| {
        let best = ways.iter().filter_map(|w| {
            let costs = w.iter().map(|(more, p)| (cost(by, p) + more, p));
            costs.min_by(|x, y| x.0.total_cmp(&y.0))
        });
        best.fold((by.abs() * 0.25, vec![]), |(sum, mut all), (c, p)| {
            all.extend(p);
            (sum + c, all)
        })
    };
    let fits = shifts.into_iter().map(fit);
    let best = fits.min_by(|x, y| x.0.total_cmp(&y.0));
    let bus = by_median.then_some((0, 0));
    bus.into_iter()
        .chain(best.map_or(vec![], |f| f.1))
        .collect()
}

/// 1 for a lane right of all traffic, -1 for one to the left, and 0 for one in
/// between.  `flip` looks against the edge.
fn curb(e: &RoadEdge, lane: usize, flip: bool) -> i32 {
    let any = |lanes: &[Lane]| i32::from(lanes.iter().any(|l| travel(l.kind)));
    let side = any(&e.lanes[..lane]) - any(&e.lanes[lane + 1..]);
    if flip { -side } else { side }
}

/// Shift that takes each lane of `a` to the lane of `b` past `node`.
fn matched(a: &RoadEdge, b: &RoadEdge, node: NodeIx, slip: Option<Side>) -> Vec<f64> {
    /// Farthest that a lane moves, in meters.
    const MOST: f64 = 4.5;
    let flip = turned(a, b, node);
    let aside = |i: usize, j: usize| seen(b, j, node, flip) - a.lane_offset(i) as f64;
    let mut shift = vec![f64::NAN; a.lanes.len()];
    for (i, j) in pairs(a, b, node, false, slip) {
        shift[i] = aside(i, j).clamp(-MOST, MOST);
    }
    for (i, l) in a.lanes.iter().enumerate() {
        if travel(l.kind) {
            continue;
        }
        let same = (0..b.lanes.len())
            .filter(|&j| b.lanes[j].kind == l.kind && (b.lanes[j].forward != flip) == l.forward)
            .filter(|&j| curb(a, i, false) * curb(b, j, flip) >= 0)
            .map(|j| aside(i, j))
            .min_by(|x, y| x.abs().total_cmp(&y.abs()));
        if let Some(by) = same {
            shift[i] = by;
        }
    }
    // Lanes which end in the middle of the street stay beside oncoming traffic,
    // and others move with their neighbors.
    let met = shift.clone();
    let known = |j: &usize| !met[*j].is_nan();
    for (i, by) in shift.iter_mut().enumerate().filter(|(_, s)| s.is_nan()) {
        let l = &a.lanes[i];
        let inward: Vec<usize> = if l.forward {
            (0..i).rev().collect()
        } else {
            (i + 1..met.len()).collect()
        };
        let beside = inward.into_iter().find(known);
        let oncoming = beside.filter(|&j| travel(l.kind) && a.lanes[j].forward != l.forward);
        let near = oncoming.or_else(|| {
            let known = (0..met.len()).filter(known);
            known.min_by_key(|&j| (a.lanes[j].forward != l.forward, i.abs_diff(j)))
        });
        *by = near.map_or(0.0, |j| met[j]);
    }
    // Lanes beside those for traffic stay on the pavement.
    let half = f64::from(a.width()).max(broad(b, node)) / 2.0;
    for (i, l) in a.lanes.iter().enumerate().filter(|(_, l)| !travel(l.kind)) {
        let (at, w) = (f64::from(a.lane_offset(i)), f64::from(l.width));
        let least = (w / 2.0 - half - at).min(0.0);
        shift[i] = shift[i].clamp(least, (half - w / 2.0 - at).max(0.0));
    }
    shift
}

impl Ribbon {
    pub fn new(
        g: &RoadGraph,
        ix: EdgeIx,
        origin: DVec2,
        drift: &Drift,
        trench: impl Fn(DVec2) -> bool,
    ) -> Self {
        let e = &g.edges[ix.ix()];
        let mut p: Vec<DVec2> = Vec::with_capacity(e.points.len());
        let mut z = Vec::with_capacity(e.points.len());
        for q in &e.points {
            let v = xy(*q) - origin;
            if p.last().is_none_or(|l: &DVec2| l.distance(v) > 0.02) {
                p.push(v);
                z.push(q[2] as f64);
            }
        }
        if p.len() < 2 {
            p.push(p[0] + DVec2::new(0.05, 0.0));
            z.push(z[0]);
        }
        let n = normals(&p);
        let s = cumulative(&p);
        let len = s[s.len() - 1];
        // Sample tapers finely enough to look curved.
        let (mut pp, mut zz, mut ss, mut nn) = (vec![], vec![], vec![], vec![]);
        for i in 0..p.len() {
            pp.push(p[i]);
            zz.push(z[i]);
            ss.push(s[i]);
            nn.push(n[i]);
            if i + 1 == p.len() {
                break;
            }
            let [a, mid, b] = [s[i], (s[i] + s[i + 1]) / 2.0, s[i + 1]].map(|s| drift.reach(e, s));
            let bend = [0, 1].map(|k| (a[k] - b[k]).abs().max((mid[k] - a[k]).abs()));
            let bend = bend[0].max(bend[1]);
            let k = if bend > 0.02 || drift.bends(s[i], s[i + 1]) {
                ((s[i + 1] - s[i]) / 3.0).ceil()
            } else {
                1.0
            };
            for j in 1..k as usize {
                let t = j as f64 / k;
                pp.push(p[i].lerp(p[i + 1], t));
                zz.push(z[i] + (z[i + 1] - z[i]) * t);
                ss.push(s[i] + (s[i + 1] - s[i]) * t);
                nn.push((p[i + 1] - p[i]).normalize().perp());
            }
        }
        let cap = |node: NodeIx| {
            let mut c = Cap::Open;
            for &o in &g.nodes[node.ix()].edges {
                let o = &g.edges[o.ix()];
                if drivable(o.class) == drivable(e.class) {
                    if o.bridge && !e.bridge {
                        c = Cap::Bridge;
                    } else if o.tunnel && !e.tunnel {
                        c = Cap::Tunnel;
                    }
                }
            }
            c
        };
        let mouth = |node: NodeIx| {
            g.nodes[node.ix()].edges.iter().any(|&o| {
                let o = &g.edges[o.ix()];
                drivable(o.class)
                    && drivable(e.class)
                    && (o.bridge, o.tunnel) != (e.bridge, e.tunnel)
            })
        };
        Self {
            mouths: [mouth(e.from), mouth(e.to)],
            reach: [f64::INFINITY; 2],
            edge: ix.0,
            half: ss.iter().map(|&s| drift.half(e, s)).collect(),
            aside: vec![0.0; ss.len()],
            bank: banking(g, ix, &ss, drift),
            trench: pp.iter().map(|&q| trench(q)).collect(),
            p: pp,
            z: zz,
            s: ss.iter().map(|s| s.min(len)).collect(),
            n: nn,
            caps: [cap(e.from), cap(e.to)],
            rank: rank(e),
            link: e.link,
            curbed: drift.curbed,
            minor: minor(e.class),
            one_way: e.lanes.iter().all(|l| l.forward) || e.lanes.iter().all(|l| !l.forward),
            planar: e.class == RoadClass::Motorway,
        }
    }

    pub fn len(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    /// Runs along the middle of the pavement, which may reach farther out on one
    /// side than on the other.
    pub fn paved(mut self, e: &RoadEdge, drift: &Drift) -> Self {
        for k in 0..self.p.len() {
            let [left, right] = drift.reach(e, self.s[k]);
            let aside = (right - left) / 2.0;
            self.p[k] -= self.n[k] * aside;
            self.half[k] = (left + right) / 2.0;
            self.aside[k] = aside;
        }
        self
    }

    /// A point of the centerline.
    pub fn center(&self, k: usize) -> DVec2 {
        self.p[k] + self.n[k] * self.aside[k]
    }

    /// The centerline and the unit left normal, `s` meters along.
    pub fn at(&self, s: f64) -> (DVec2, DVec2) {
        let k = self.s.partition_point(|&x| x < s);
        let k = k.clamp(1, self.s.len() - 1);
        let part = (s - self.s[k - 1]) / (self.s[k] - self.s[k - 1]).max(1e-6);
        let part = part.clamp(0.0, 1.0);
        (
            self.center(k - 1).lerp(self.center(k), part),
            self.n[k - 1].lerp(self.n[k], part),
        )
    }

    /// Half the width, and the unit left normal, at a point on the centerline.
    pub fn across(&self, q: DVec2) -> Option<(f64, DVec2)> {
        (1..self.p.len()).find_map(|i| {
            let (a, d) = (self.p[i - 1], self.p[i] - self.p[i - 1]);
            let t = (q - a).dot(d) / d.length_squared().max(1e-9);
            let on = (-0.01..=1.01).contains(&t) && q.distance(a + d * t) < 0.05;
            let half = self.half[i - 1] + (self.half[i] - self.half[i - 1]) * t;
            on.then(|| (half, d.normalize_or_zero().perp()))
        })
    }

    /// Runs of points whose segments come within `margin` meters of the tile.
    pub fn stretches(&self, margin: f64) -> Vec<std::ops::RangeInclusive<usize>> {
        let mut out: Vec<std::ops::RangeInclusive<usize>> = Vec::new();
        for i in 1..self.p.len() {
            let m = margin + self.half[i - 1].max(self.half[i]);
            let (lo, hi) = (
                self.p[i - 1].min(self.p[i]) - m,
                self.p[i - 1].max(self.p[i]) + m,
            );
            if hi.cmplt(DVec2::ZERO).any() || lo.cmpgt(DVec2::splat(TILE_SIZE)).any() {
                continue;
            }
            match out.last_mut() {
                Some(r) if *r.end() == i - 1 => *r = *r.start()..=i,
                _ => out.push(i - 1..=i),
            }
        }
        out
    }

    /// The part from `a` to `b` meters along the edge.
    pub fn cut(&self, a: f64, b: f64) -> Self {
        let mut out = Self {
            p: vec![],
            z: vec![],
            s: vec![],
            n: vec![],
            half: vec![],
            aside: vec![],
            bank: vec![],
            trench: vec![],
            ..self.clone()
        };
        let mut push = |i: usize, t: f64| {
            let j = (i + 1).min(self.p.len() - 1);
            let mix = |v: &[f64]| v[i] + (v[j] - v[i]) * t;
            out.p.push(self.p[i].lerp(self.p[j], t));
            out.n.push(if t > 0.0 {
                (self.p[j] - self.p[i]).normalize_or_zero().perp()
            } else {
                self.n[i]
            });
            out.z.push(mix(&self.z));
            out.s.push(mix(&self.s));
            out.half.push(mix(&self.half));
            out.aside.push(mix(&self.aside));
            out.bank.push(mix(&self.bank));
            out.trench.push(self.trench[i]);
        };
        for i in 0..self.p.len() {
            let s = self.s[i];
            if (a..=b).contains(&s) {
                push(i, 0.0);
            }
            let Some(&next) = self.s.get(i + 1) else {
                break;
            };
            for cut in [a, b] {
                if s < cut && cut < next {
                    push(i, (cut - s) / (next - s));
                }
            }
        }
        out
    }

    /// Strip along one side, from `a` to `b` meters beyond the pavement edge.
    /// `side` is 1 for left, and -1 for right.
    pub fn strip(
        &self,
        r: std::ops::RangeInclusive<usize>,
        side: f64,
        a: f64,
        b: f64,
    ) -> Vec<DVec2> {
        let at = |i: usize, o: f64| self.p[i] + self.n[i] * (side * (self.half[i] + o));
        let inner = r.clone().map(|i| at(i, a));
        inner.chain(r.rev().map(|i| at(i, b))).collect()
    }

    /// Pavement widened by `grow` on both sides, running `extend` meters past
    /// the edge's ends.
    pub fn outline(
        &self,
        r: std::ops::RangeInclusive<usize>,
        grow: f64,
        extend: [f64; 2],
    ) -> Vec<DVec2> {
        let n = self.p.len();
        let ends = |i: usize| {
            if i == 0 {
                (self.p[0] - self.p[1]).normalize() * extend[0]
            } else if i + 1 == n {
                (self.p[n - 1] - self.p[n - 2]).normalize() * extend[1]
            } else {
                DVec2::ZERO
            }
        };
        let at =
            |i: usize, side: f64| self.p[i] + self.n[i] * (side * (self.half[i] + grow)) + ends(i);
        let right = r.clone().map(|i| at(i, -1.0));
        right.chain(r.rev().map(|i| at(i, 1.0))).collect()
    }
}

/// Greatest cross slope on mountain highways, and elsewhere.
const BANK: (f64, f64) = (0.08, 0.06);

/// City streets with curbs keep the crown in curves.
fn banks(e: &RoadEdge, curbed: bool) -> bool {
    let open = matches!(e.class, RoadClass::Motorway | RoadClass::Trunk) || e.link || !curbed;
    open && street(e.class) && e.class != RoadClass::Busway
}

/// Cross slope at each distance in `at` along an edge.
fn banking(g: &RoadGraph, ix: EdgeIx, at: &[f64], drift: &Drift) -> Vec<f64> {
    const STEP: f64 = 6.0;
    /// Meters over which the cross slope runs out.
    const RUNOUT: f64 = 30.0;
    let e = &g.edges[ix.ix()];
    if !banks(e, drift.curbed) {
        return vec![0.0; at.len()];
    }
    // Follow the road past both ends, so that neighbors agree at the node.
    let mut line: Vec<DVec2> = e.points.iter().map(|&p| xy(p)).collect();
    let mut before = 0.0;
    for start in [true, false] {
        let (mut edge, mut node) = (ix, if start { e.from } else { e.to });
        let mut run = 0.0;
        if start {
            line.reverse();
        }
        while run < 70.0 {
            let Some(next) = continuation(g, edge, node) else {
                break;
            };
            let r = &g.edges[next.ix()];
            let mut p: Vec<DVec2> = r.points.iter().map(|&p| xy(p)).collect();
            if r.to == node {
                p.reverse();
            }
            line.extend(p.into_iter().skip(1));
            run += length(r);
            node = if r.from == node { r.to } else { r.from };
            edge = next;
            if edge == ix {
                break;
            }
        }
        if start {
            line.reverse();
            before = run;
        }
    }
    line.dedup_by(|a, b| a.distance(*b) < 0.02);
    let s = cumulative(&line);
    let total = s[s.len() - 1];
    let point = |d: f64| {
        let d = d.clamp(0.0, total);
        let i = s.partition_point(|&x| x <= d).clamp(1, s.len() - 1);
        line[i - 1].lerp(line[i], (d - s[i - 1]) / (s[i] - s[i - 1]))
    };
    let (rural, v) = (
        !e.link && e.class != RoadClass::Motorway,
        e.speed_limit as f64,
    );
    let most = if rural { BANK.0 } else { BANK.1 };
    let slope = |d: f64| {
        let (a, b, c) = (point(d - 14.0), point(d), point(d + 14.0));
        let area = (b - a).perp_dot(c - b);
        let curve = 2.0 * area / (a.distance(b) * b.distance(c) * a.distance(c)).max(1.0);
        // Share of the sideways force that a curve at the design limit has.
        let share = (v * v * curve / 9.81 / (most + 0.15)).clamp(-1.0, 1.0);
        // A left turn raises the right side.
        -most * share * (2.0 - share.abs())
    };
    let lo = (before / STEP).floor() as i64 - 6;
    let hi = ((before + at[at.len() - 1]) / STEP).ceil() as i64 + 6;
    let raw: Vec<f64> = (lo..=hi).map(|k| slope(k as f64 * STEP)).collect();
    // Run the slope in and out over the length of a real transition.
    let eased = |k: i64| {
        (-4..=4)
            .map(|j: i64| raw[(k + j - lo).clamp(0, hi - lo) as usize] * (5 - j.abs()) as f64)
            .sum::<f64>()
            / 25.0
    };
    at.iter()
        .map(|&x| {
            let q = (before + x) / STEP;
            let k = q.floor();
            let (a, b) = (eased(k as i64), eased(k as i64 + 1));
            let left = [x, at[at.len() - 1] - x];
            let ends = drift.level.iter().zip(left);
            let keep = ends.map(|(l, x)| if *l { smooth(x / RUNOUT) } else { 1.0 });
            (a + (b - a) * (q - k)) * keep.product::<f64>()
        })
        .collect()
}

pub fn cumulative(p: &[DVec2]) -> Vec<f64> {
    let mut s = vec![0.0; p.len()];
    for i in 1..p.len() {
        s[i] = s[i - 1] + p[i].distance(p[i - 1]);
    }
    s
}

pub fn normals(p: &[DVec2]) -> Vec<DVec2> {
    let dir = |i: usize| (p[i + 1] - p[i]).normalize_or_zero();
    (0..p.len())
        .map(|i| {
            let a = if i > 0 { dir(i - 1) } else { DVec2::ZERO };
            let b = if i + 1 < p.len() { dir(i) } else { DVec2::ZERO };
            (a + b)
                .normalize_or(if a == DVec2::ZERO { b } else { a })
                .perp()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn street(from: u32, to: u32, forward: &[bool]) -> RoadEdge {
        let lane = |&forward: &bool| Lane {
            kind: LaneKind::Drive,
            forward,
            width: 3.5,
            turns: 0,
        };
        RoadEdge {
            from: NodeIx(from),
            to: NodeIx(to),
            points: vec![],
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Secondary,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 13.0,
            lanes: forward.iter().map(lane).collect(),
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Asphalt,
            lit: false,
            traced: None,
        }
    }

    #[test]
    fn one_shift_suits_traffic_both_ways() {
        // One lane more for traffic along the street.
        let a = street(0, 1, &[false, false, true, true]);
        let b = street(1, 2, &[false, false, true, true, true]);
        let on = [(2, 2), (3, 3), (0, 0), (1, 1)];
        assert_eq!(pairs(&a, &b, NodeIx(1), false, None), on);
        // The same street, drawn from the far end.
        let b = street(2, 1, &[false, false, false, true, true]);
        let on = [(2, 2), (3, 1), (0, 4), (1, 3)];
        assert_eq!(pairs(&a, &b, NodeIx(1), false, None), on);
    }

    #[test]
    fn a_turn_lane_opens_beside_oncoming_traffic() {
        let near = street(0, 1, &[false, true]);
        let mut a = street(1, 2, &[false, true, true]);
        a.lanes[1].turns = TURN_LEFT;
        let far = street(2, 3, &[false, true]);
        assert!(!holds(&a, &near, NodeIx(1)));
        let shift = matched(&a, &near, NodeIx(1), None);
        assert_eq!(shift[0], shift[1]);
        assert!(shift[0] > shift[2]);
        // The turn lane keeps room up to the stop line.
        assert!(holds(&a, &far, NodeIx(2)));
        assert!(!holds(&far, &a, NodeIx(2)));
    }

    #[test]
    fn a_slip_lane_adds_a_lane_beside_it() {
        let (a, b) = (street(0, 1, &[true; 2]), street(1, 2, &[true; 3]));
        let on = |side| pairs(&a, &b, NodeIx(1), false, Some(side));
        assert_eq!(on(Side::Right), [(0, 0), (1, 1)]);
        assert_eq!(on(Side::Left), [(0, 1), (1, 2)]);
    }

    #[test]
    fn a_bus_lane_by_the_median_runs_on() {
        let bus = |mut e: RoadEdge| {
            e.lanes[0].kind = LaneKind::Bus;
            e
        };
        // A left-turn lane opens, and goes on past a node.
        let a = bus(street(0, 1, &[true; 3]));
        let mut b = bus(street(1, 2, &[true; 4]));
        b.lanes[1].turns = TURN_LEFT;
        let on = [(0, 0), (1, 2), (2, 3)];
        assert_eq!(pairs(&a, &b, NodeIx(1), false, None), on);
        let mut c = b.clone();
        (c.from, c.to) = (NodeIx(2), NodeIx(3));
        let on = [(0, 0), (1, 1), (2, 2), (3, 3)];
        assert_eq!(pairs(&b, &c, NodeIx(2), false, None), on);
    }

    #[test]
    fn a_shoulder_stays_at_the_curb() {
        // Canyon Boulevard at Broadway in Boulder, westbound.
        let mut before = street(0, 1, &[true, true, true]);
        let mut beyond = street(1, 2, &[true, true, true]);
        before.lanes[0].kind = LaneKind::Shoulder;
        beyond.lanes[2].kind = LaneKind::Shoulder;
        let shift = matched(&beyond, &before, NodeIx(1), None);
        assert!(shift[2].abs() < 0.1, "{shift:?}");
    }

    #[test]
    fn halves_of_a_street_stay_on_their_side() {
        let whole = street(0, 1, &[false, true]);
        let away = street(1, 2, &[true, true]);
        assert_eq!(pairs(&away, &whole, NodeIx(1), true, None), [(0, 1)]);
        let back = street(2, 1, &[true, true]);
        assert_eq!(pairs(&back, &whole, NodeIx(1), true, None), [(0, 0)]);
        // A lane for left turns goes on from the undivided part.
        let mut whole = street(0, 1, &[false, true, true]);
        whole.lanes[1].turns = TURN_LEFT;
        let mut away = street(1, 2, &[true, true]);
        away.lanes[0].turns = TURN_LEFT;
        assert_eq!(
            pairs(&away, &whole, NodeIx(1), true, None),
            [(0, 1), (1, 2)]
        );
    }
}
