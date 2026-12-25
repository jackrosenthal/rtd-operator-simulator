//! Concrete barriers between the roadways of a freeway.

use glam::{DMat3, DVec2, DVec3, Vec2, Vec3};
use rtd_core::world::{EdgeIx, LaneKind, RoadClass, RoadEdge, Surface};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::{Drift, Ribbon};
use rtd_world::{Obstacle, ObstacleKind};

use crate::drape::Drape;
use crate::kit::{Builder, Skin, contains, segment};
use crate::paint::GroundMaterials;

/// Widest strip between the shoulders which holds a barrier instead of grass.
pub const NARROW: f64 = 2.6;
/// The same between express lanes, which always have a barrier.
const EXPRESS: f64 = 8.0;
/// The same beside reversible lanes, which have barriers on both sides.
const WALLED: f64 = 7.0;
/// Least room for a barrier between the lanes.
const LEAST: f64 = 1.0;
/// The same between roads which run the same way.  Express lanes with a painted
/// buffer have less.
const SHOULDERS: f64 = 3.5;
const STEP: f64 = 6.0;
/// Shorter pieces stand only where the whole road is that short.
const SHORT: f64 = 25.0;
/// Longest breaks to close between pieces which line up, where the lanes change:
/// between opposite directions, and between roads which run the same way or where
/// the direction which draws the barrier changes.
const BREAK: [f32; 2] = [45.0, 12.0];
/// How far aside the next of such pieces may start.
const ASIDE: [f32; 2] = [4.0, 1.5];
/// How far the next may start before the end of the last.
const LAP: f32 = 15.0;
/// Meters to each side which shape a point of the line, as a standard deviation.
const REACH: f64 = 35.0;
/// Least room between a barrier's middle and a lane.
const CLEAR: f64 = 0.35;
/// Tiles which share a barrier have to see the same roads around the border.
const MARGIN: f64 = 250.0;

/// The direction whose traffic draws the barrier for both.
const AXIS: DVec2 = DVec2::new(0.42, 0.91);

struct Road<'a> {
    e: &'a RoadEdge,
    r: Ribbon,
    part: u32,
    /// Lanes which run both ways by the time of day.
    reversible: bool,
    express: bool,
    drift: Drift,
}

/// A point on the centerline of a road.
struct Station {
    p: DVec2,
    /// Meters along the road.
    s: f64,
    half: f64,
    /// Direction to the left.
    left: DVec2,
    z: f64,
}

impl Road<'_> {
    /// Has the high barrier of the freeways rebuilt with express lanes.
    fn rebuilt(&self) -> bool {
        self.express && !self.reversible && self.e.surface == Surface::Concrete
    }

    /// Meters from the centerline to the outside of the last lane for traffic,
    /// on the left or on the right.
    fn lanes(&self, s: f64, left: bool) -> f64 {
        let sign = if left { -1.0 } else { 1.0 };
        let lanes = self.e.lanes.iter().enumerate();
        lanes
            .filter(|(_, l)| l.kind != LaneKind::Shoulder)
            .map(|(i, l)| {
                let at = self.e.lane_offset(i) as f64 + self.drift.lane(i, s);
                sign * at + l.width as f64 / 2.0
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Points every few meters.
    fn stations(&self) -> impl Iterator<Item = Station> {
        let r = &self.r;
        (1..r.p.len()).flat_map(move |i| {
            let count = (r.p[i].distance(r.p[i - 1]) / STEP).ceil().max(1.0) as usize;
            (usize::from(i > 1)..=count).map(move |k| {
                let t = k as f64 / count as f64;
                let mix = |v: &[f64]| v[i - 1] + (v[i] - v[i - 1]) * t;
                Station {
                    p: r.p[i - 1].lerp(r.p[i], t),
                    s: mix(&r.s),
                    half: mix(&r.half),
                    left: r.n[i - 1].lerp(r.n[i], t).normalize_or_zero(),
                    z: mix(&r.z),
                }
            })
        })
    }
}

fn freeway(e: &RoadEdge) -> bool {
    e.class == RoadClass::Motorway && !e.link && !e.tunnel
}

/// A piece of barrier.
struct Run {
    points: Vec<Post>,
    /// The road beside, by position.
    road: usize,
    /// Stands between opposite directions.
    opposed: bool,
}

#[derive(Clone, Copy)]
struct Post {
    p: Vec3,
    /// To the left of the line, and how far the barrier can move that way or
    /// back without standing on a lane.
    left: Vec2,
    room: f32,
    /// The part of the surface below.
    part: u32,
    /// Stands only on pavement: on a bridge, or in a longer break between two
    /// pieces.
    paved: bool,
}

/// Where a barrier fits beside a road.
struct Middle {
    at: DVec2,
    /// Between the lanes of both roads.
    room: f64,
    /// Between the pavement of both roads.
    gap: f64,
    /// The other road runs the other way.
    opposed: bool,
}

/// Where the barrier stands beside a road, midway between the lanes of both, on
/// the side `n`.  Of two opposite directions, only one has a barrier.
fn middle(roads: &[Road], a: &Road, at: &Station, n: DVec2, left: bool) -> Option<Middle> {
    let &Station { p, s, half, .. } = at;
    let reach = half + EXPRESS + 15.0;
    let d = if left { -n.perp() } else { n.perp() };
    let mut best: Option<(f64, f64, f64, f64, DVec2, &Road)> = None;
    for o in roads.iter().filter(|o| !std::ptr::eq(*o, a)) {
        for k in 1..o.r.p.len() {
            let (u, v) = (o.r.p[k - 1], o.r.p[k]);
            let (cu, cv) = ((u - p).dot(d), (v - p).dot(d));
            if cu * cv > 0.0 || cu == cv {
                continue;
            }
            let t = cu / (cu - cv);
            let at = (u.lerp(v, t) - p).dot(n);
            if at < 0.5 || at > reach {
                continue;
            }
            let along = (v - u).normalize_or_zero().dot(d);
            if along.abs() < 0.9 || best.is_some_and(|b| b.0 <= at) {
                continue;
            }
            let theirs = o.r.half[k - 1] + (o.r.half[k] - o.r.half[k - 1]) * t;
            let on = o.r.s[k - 1] + (o.r.s[k] - o.r.s[k - 1]) * t;
            let way = -o.r.n[k - 1].lerp(o.r.n[k], t).perp();
            best = Some((at, theirs, along, on, way, o));
        }
    }
    let (at, theirs, along, on, way, o) = best?;
    let gap = at - theirs - half;
    let most = if a.reversible {
        WALLED
    } else if a.express && o.express && along < 0.0 {
        EXPRESS
    } else {
        NARROW
    };
    let fits = gap < most;
    let inner = (a.lanes(s, left), at - o.lanes(on, left == (along < 0.0)));
    let room = inner.1 - inner.0;
    // Counts both headings, so that the two directions never agree to leave the
    // barrier to each other.
    let draws = (d - way).dot(AXIS) > 0.0;
    let parted = room > LEAST
        && (a.reversible || !o.reversible && if along < 0.0 { draws } else { room > SHOULDERS });
    (parted && fits && a.part == o.part).then(|| Middle {
        at: p + n * (inner.0 + inner.1) / 2.0,
        room,
        gap,
        opposed: along < 0.0,
    })
}

fn roads<'a>(b: &'a SurfaceBuilder, edges: &[EdgeIx], origin: DVec2) -> Vec<Road<'a>> {
    edges
        .iter()
        .filter(|e| freeway(&b.roads.edges[e.ix()]))
        .map(|&ix| {
            let e = &b.roads.edges[ix.ix()];
            let ways = |f| {
                e.lanes
                    .iter()
                    .any(|l| l.forward == f && l.kind != LaneKind::Shoulder)
            };
            Road {
                e,
                r: Ribbon::new(&b.roads, ix, origin, &b.drift(ix), |_| false),
                part: b.part(ix),
                reversible: ways(true) && ways(false),
                express: e.lanes.iter().any(|l| l.kind == LaneKind::Express),
                drift: b.drift(ix),
            }
        })
        .collect()
}

pub fn build(
    out: &mut Builder,
    b: &SurfaceBuilder,
    drapes: &[(u32, Drape)],
    origin: DVec2,
    m: &GroundMaterials,
) {
    for Piece { points, high } in pieces(b, drapes, origin) {
        barrier(out, &points, high, origin, m);
    }
}

/// The barriers which `build` draws.
pub(crate) fn solids(b: &SurfaceBuilder, drapes: &[(u32, Drape)], origin: DVec2) -> Vec<Obstacle> {
    /// Half the width at the height of a bus's body.
    const HALF: f64 = 0.2;
    let mut out = Vec::new();
    for Piece { points, high } in pieces(b, drapes, origin) {
        let profile = shape(high);
        let top = f64::from(profile[profile.len() - 1].1);
        let held = |w: &&[Vec3]| here(w[0].midpoint(w[1]).truncate());
        out.extend(points.windows(2).filter(held).map(|w| {
            let [a, b] = [w[0], w[1]].map(|p| p.as_dvec3());
            Obstacle {
                a: origin + a.truncate(),
                b: origin + b.truncate(),
                radius: HALF,
                z: (a.z.min(b.z), a.z.max(b.z) + top),
                kind: ObstacleKind::Barrier,
            }
        }));
    }
    out
}

/// A barrier around the tile, which stands on the ground inside the tile.
struct Piece {
    points: Vec<Vec3>,
    high: bool,
}

fn pieces(b: &SurfaceBuilder, drapes: &[(u32, Drape)], origin: DVec2) -> Vec<Piece> {
    let mut out = Vec::new();
    let roads = around(b, origin);
    let busways = busways(b, origin);
    for run in runs(&roads) {
        let high = roads[run.road].rebuilt();
        // Ends the piece so far.
        let mut end = |points: &mut Vec<Vec3>| {
            let points = std::mem::take(points);
            if len(&points) >= SHORT as f32 {
                out.push(Piece { points, high });
            }
        };
        let mut points: Vec<Vec3> = Vec::new();
        let mut side: Option<bool> = None;
        for q in &run.points {
            let drape = drapes.iter().find(|d| d.0 == q.part);
            let place = |p: Vec3| match drape.map(|d| d.1.ground(p.truncate())) {
                _ if !here(p.truncate()) => Some(p),
                Some(Some(g)) => Some(p.with_z(g.0)),
                Some(None) if !q.paved => Some(p),
                // Decks apart from each other have parapets instead.
                _ => None,
            };
            let mut found = place(q.p);
            if let Some(aside) = found.and_then(|p| busways.iter().find_map(|w| w.aside(p))) {
                let level = |p: &Vec3| (p.z - q.p.z).abs() < 1.0;
                let open = |p: &Vec3| busways.iter().all(|w| w.aside(*p).is_none());
                found = (aside.length() <= q.room)
                    .then(|| place(q.p + aside.extend(0.0)))
                    .flatten()
                    .filter(|p| level(p) && open(p));
                // The barrier may not cross to the other side.
                let now = aside.dot(q.left) > 0.0;
                if found.is_some() && side.replace(now).is_some_and(|s| s != now) {
                    end(&mut points);
                }
            }
            match found {
                Some(p) => points.push(p),
                None => {
                    side = None;
                    end(&mut points);
                }
            }
        }
        if len(&points) >= SHORT as f32 || points.len() == run.points.len() {
            out.push(Piece { points, high });
        }
    }
    out
}

/// A road for buses alone, which may run between the roadways of a freeway.
struct Busway {
    points: Vec<Vec3>,
    half: f32,
}

impl Busway {
    /// The way out for a barrier at `p` which stands in the way of a bus.  The
    /// road may also pass far above or below.
    fn aside(&self, p: Vec3) -> Option<Vec2> {
        const ROOM: f32 = 0.5;
        const APART: f32 = 5.0;
        let out = |w: &[Vec3]| {
            let (d, t) = segment(p.truncate(), w[0].truncate(), w[1].truncate());
            let at = w[0].lerp(w[1], t);
            let short = self.half + ROOM - d;
            let across = (w[1] - w[0]).truncate().normalize_or(Vec2::X).perp();
            let out = (p - at).truncate().normalize_or(across);
            (short > 0.01 && (at.z - p.z).abs() < APART).then(|| out * (short + 0.05))
        };
        let all = self.points.windows(2).filter_map(out);
        all.max_by(|a, b| a.length().total_cmp(&b.length()))
    }
}

fn busways(b: &SurfaceBuilder, origin: DVec2) -> Vec<Busway> {
    b.edges_within(origin - MARGIN, origin + 512.0 + MARGIN)
        .into_iter()
        .map(|e| &b.roads.edges[e.ix()])
        .filter(|e| e.class == RoadClass::Busway)
        .map(|e| Busway {
            points: (e.points.iter())
                .map(|&p| (DVec3::from(p.map(f64::from)) - origin.extend(0.0)).as_vec3())
                .collect(),
            half: e.width() / 2.0,
        })
        .collect()
}

fn len(points: &[Vec3]) -> f32 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Where the barriers around the tile at `origin` run.
pub fn lines(b: &SurfaceBuilder, origin: DVec2) -> Vec<Vec<Vec3>> {
    let runs = runs(&around(b, origin));
    let points = |r: Run| r.points.into_iter().map(|q| q.p).collect();
    runs.into_iter().map(points).collect()
}

/// Middles of the high barriers on one part of the surface, where dirt gathers
/// along the foot.
pub fn feet(b: &SurfaceBuilder, part: u32, origin: DVec2) -> Vec<Vec<DVec2>> {
    let roads = around(b, origin);
    let mut out = Vec::new();
    for run in runs(&roads) {
        if roads[run.road].rebuilt() {
            let pieces = run.points.split(|q| q.part != part);
            out.extend(pieces.filter(|p| p.len() > 1).map(|p| {
                let middle = |q: &Post| q.p.truncate().as_dvec2();
                p.iter().map(middle).collect()
            }));
        }
    }
    out
}

fn around(b: &SurfaceBuilder, origin: DVec2) -> Vec<Road<'_>> {
    let edges = b.edges_within(origin - MARGIN, origin + 512.0 + MARGIN);
    roads(b, &edges, origin)
}

/// Barriers beside the roads.
fn runs(roads: &[Road]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (road, a) in roads.iter().enumerate() {
        for side in if a.reversible {
            &[1.0, -1.0][..]
        } else {
            &[1.0]
        } {
            let mut run = Run::new(road);
            for at in a.stations() {
                let n = at.left * *side;
                let found = middle(roads, a, &at, n, *side > 0.0);
                let Some(f) = found else {
                    runs.push(std::mem::replace(&mut run, Run::new(road)));
                    continue;
                };
                run.points.push(Post {
                    p: f.at.as_vec2().extend(at.z as f32),
                    left: at.left.as_vec2(),
                    room: (f.room / 2.0 - CLEAR).max(0.0) as f32,
                    part: a.part,
                    paved: a.e.bridge,
                });
                run.opposed = f.opposed;
            }
            runs.push(run);
        }
    }
    runs.retain(|r| r.points.len() > 1);
    while let Some((i, j, turned)) = follow(&runs) {
        match turned {
            Some(End::Last) => runs[j] = runs[j].turned(),
            Some(End::First) => runs[i] = runs[i].turned(),
            None => {}
        }
        let next = runs[j].points.clone();
        runs[i].join(&next);
        runs.remove(j);
    }
    runs.retain(|r| r.len() >= SHORT.min(roads[r.road].r.len() * 0.9) as f32);
    for run in &mut runs {
        straighten(&mut run.points);
    }
    // Lanes which the map splits into two roads each have the same barrier.
    runs.sort_by(|a, b| b.len().total_cmp(&a.len()));
    let mut out: Vec<Run> = Vec::new();
    for run in runs {
        if !out.iter().any(|o| o.covers(&run)) {
            out.push(run);
        }
    }
    out
}

/// Ends at which two pieces meet which run opposite ways, since the direction
/// which draws the barrier changes there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    First,
    Last,
}

/// Two runs by index, and which of them to turn.
type Pair = (usize, usize, Option<End>);

/// Two pieces of which the second goes on where the first ends, once the first
/// is turned if both begin there, or the second if both end there.
fn follow(runs: &[Run]) -> Option<Pair> {
    let turned: Vec<Run> = runs.iter().map(Run::turned).collect();
    let mut best: Option<(f32, Pair)> = None;
    for i in 0..runs.len() {
        for j in (0..runs.len()).filter(|&j| j != i) {
            let mut ways = vec![(&runs[i], &runs[j], None)];
            if runs[i].opposed && i < j {
                ways.push((&runs[i], &turned[j], Some(End::Last)));
                ways.push((&turned[i], &runs[j], Some(End::First)));
            }
            for (a, b, end) in ways {
                // The walls beside reversible lanes may also run opposite ways.
                let near = !a.opposed || end.is_some();
                if let Some(gap) = a.gap(b, near)
                    && best.is_none_or(|o| gap < o.0)
                {
                    best = Some((gap, (i, j, end)));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Whether `q` lies ahead of the end of a piece which runs along `way`.
fn beyond(end: Vec3, way: Vec2, q: &Post) -> bool {
    (q.p - end).truncate().dot(way) > 0.5
}

impl Run {
    fn new(road: usize) -> Self {
        Self {
            points: Vec::new(),
            road,
            opposed: false,
        }
    }

    fn len(&self) -> f32 {
        self.points
            .windows(2)
            .map(|w| w[0].p.distance(w[1].p))
            .sum()
    }

    /// Direction into the point `i`.
    fn heading(&self, i: usize) -> Vec2 {
        let d = self.points[i].p - self.points[i - 1].p;
        d.truncate().normalize_or_zero()
    }

    /// Meters between the end and the start of another run which goes on there,
    /// within the smaller limits if `near`.
    fn gap(&self, next: &Run, near: bool) -> Option<f32> {
        let last = self.points.len() - 1;
        let (end, way) = (self.points[last].p, self.heading(last));
        let to = next.points[0].p - end;
        let kind = usize::from(near);
        let (along, aside) = (to.truncate().dot(way), to.truncate().perp_dot(way).abs());
        (self.opposed == next.opposed
            && (-LAP..BREAK[kind]).contains(&along)
            && aside < ASIDE[kind] + along.max(0.0) * 0.1
            && to.z.abs() < 1.0 + along.max(0.0) * 0.1
            && next.heading(1).dot(way) > 0.97
            && next.points.iter().any(|q| beyond(end, way, q)))
        .then_some(along.abs())
    }

    /// The same barrier, listed from the other end.
    fn turned(&self) -> Self {
        let turn = |q: &Post| Post {
            left: -q.left,
            ..*q
        };
        Self {
            points: self.points.iter().rev().map(turn).collect(),
            ..*self
        }
    }

    /// Whether most of another run lies along this one.
    fn covers(&self, o: &Run) -> bool {
        let near = |q: &&Post| {
            let p = q.p.truncate();
            self.points.windows(2).any(|w| {
                let (a, z) = (w[0].p.truncate(), w[1].p.truncate());
                let t = (p - a).dot(z - a) / (z - a).length_squared().max(1e-6);
                p.distance(a.lerp(z, t.clamp(0.0, 1.0))) < 1.0 && (w[0].p.z - q.p.z).abs() < 2.0
            })
        };
        o.points.iter().filter(near).count() * 3 > o.points.len() * 2
    }

    /// Goes on with the points of another run which lie ahead.
    fn join(&mut self, next: &[Post]) {
        let last = self.points.len() - 1;
        let (a, way) = (self.points[last], self.heading(last));
        let first = next.iter().position(|q| beyond(a.p, way, q));
        let next = &next[first.unwrap_or(next.len() - 1)..];
        let z = next[0];
        let count = (a.p.distance(z.p) / STEP as f32).ceil() as usize;
        self.points.extend((1..count).map(|k| {
            let t = k as f32 / count as f32;
            Post {
                p: a.p.lerp(z.p, t),
                left: a.left.lerp(z.left, t).normalize_or(a.left),
                paved: a.paved || z.paved || count > 2,
                ..a
            }
        }));
        self.points.extend_from_slice(next);
    }
}

/// Runs a barrier in one smooth line where the map moves the lanes at a point,
/// as far as the lanes leave room.
fn straighten(points: &mut Vec<Post>) {
    const ROUNDS: usize = 3;
    let start: Vec<Post> = points.clone();
    let mut moved = vec![0.0; points.len()];
    for round in 1..=ROUNDS {
        let aside: Vec<f32> = (0..points.len()).map(|i| aside(points, i)).collect();
        for (i, q) in points.iter_mut().enumerate() {
            moved[i] += aside[i];
            // A smooth line matters more than the last bit of room.
            if round < ROUNDS {
                moved[i] = f32::clamp(moved[i], -q.room, q.room);
            }
            q.p = start[i].p + (q.left * moved[i]).extend(0.0);
        }
    }
    // Points on both sides of a step now lie on top of each other.
    let mut last: Option<Vec2> = None;
    points.retain(|q| {
        let p = q.p.truncate();
        let keep = last.is_none_or(|l| (l - p).dot(q.left.perp()) > 0.5);
        if keep {
            last = Some(p);
        }
        keep
    });
}

/// How far the parabola through the points around lies aside from the point `i`.
fn aside(points: &[Post], i: usize) -> f32 {
    let (o, n) = (points[i].p.truncate(), points[i].left);
    let place = |q: &Post| {
        let d = (q.p.truncate() - o).as_dvec2();
        (d.perp_dot(n.as_dvec2()) / REACH, d.dot(n.as_dvec2()))
    };
    let near = |j: &usize| place(&points[*j]).0.abs() < 3.0;
    let from = (0..i).rev().take_while(near).last().unwrap_or(i);
    let to = (i..points.len()).take_while(near).last().unwrap_or(i);
    let (mut m, mut v) = (DMat3::ZERO, DVec3::ZERO);
    for j in from..=to {
        let gap = |k: usize| f64::from(points[k].p.distance(points[k + 1].p));
        let before = if j > 0 { gap(j - 1) } else { 0.0 };
        let after = if j + 1 < points.len() { gap(j) } else { 0.0 };
        let (x, y) = place(&points[j]);
        let w = (before + after) * (-x * x / 2.0).exp();
        let row = DVec3::new(1.0, x, x * x);
        m += DMat3::from_cols(row, row * x, row * x * x) * w;
        v += row * w * y;
    }
    // Too few points for a parabola.
    if m.determinant().abs() <= 1e-6 * m.x_axis.x.powi(3) {
        return 0.0;
    }
    (m.inverse() * v).x as f32
}

/// Whether the tile holds `p`.
fn here(p: Vec2) -> bool {
    p.cmpge(Vec2::ZERO).all() && p.cmplt(Vec2::splat(512.0)).all()
}

/// One side from the foot to the top, as half widths and heights.
type Profile = &'static [(f32, f32)];
/// CDOT's Type 7, 32 inches high, which stands on most freeways.
const LOW: Profile = &[
    (0.3, -0.1),
    (0.3, 0.08),
    (0.19, 0.33),
    (0.114, 0.785),
    (0.09, 0.81),
];
/// 42 inches high, as on the rebuilt part of US 36.
const HIGH: Profile = &[
    (0.3, -0.1),
    (0.3, 0.05),
    (0.18, 0.27),
    (0.114, 1.045),
    (0.09, 1.07),
];
/// Grime along the ground.
const GRIMY: f32 = 0.9;

/// Meters between joints.
const JOINT: f32 = 6.1;
/// Width and height of a reflector, and the drop from the top.
const REFLECTOR: [f32; 3] = [0.75, 0.15, 0.09];
/// Joints between the white markers on top of a high barrier.
const MARKERS: f32 = 10.0;

/// The barrier through US 36 & Table Mesa Station has a reflector on every
/// piece in photos of 2024.  Photos of other freeways show no such row.
fn reflectors(p: DVec2) -> bool {
    const ENDS: [DVec2; 2] = [
        DVec2::new(-20_485.0, 26_237.0),
        DVec2::new(-19_455.0, 25_623.0),
    ];
    let along = ENDS[1] - ENDS[0];
    let q = p - ENDS[0];
    let s = q.dot(along) / along.length_squared();
    (0.0..1.0).contains(&s) && (q - along * s).length() < 120.0
}

fn shape(high: bool) -> Profile {
    if high { HIGH } else { LOW }
}

fn barrier(out: &mut Builder, run: &[Vec3], high: bool, origin: DVec2, m: &GroundMaterials) {
    let profile = shape(high);
    let skin = Skin::from(m.barrier);
    let last = run.len().saturating_sub(1);
    let across = |i: usize| {
        let d = run[(i + 1).min(last)] - run[i.saturating_sub(1)];
        d.truncate().normalize_or(Vec2::X).perp()
    };
    let at = |i: usize, side: f32, (x, z): (f32, f32)| run[i] + (across(i) * side * x).extend(z);
    let top = profile[profile.len() - 1];
    let mut next = JOINT / 2.0;
    let mut walked = 0.0;
    for i in 1..run.len() {
        let j = i - 1;
        let len = run[i].distance(run[j]);
        let start = next;
        next += ((len - next) / JOINT).ceil().max(0.0) * JOINT - len;
        let from = walked;
        walked += len;
        if !here(run[i].midpoint(run[j]).truncate()) {
            continue;
        }
        for (k, w) in profile.windows(2).enumerate() {
            let skin = if k == 0 { skin.shaded(GRIMY) } else { skin };
            let side = |a: usize, b: usize, s: f32| {
                [
                    at(a, s, w[0]),
                    at(b, s, w[0]),
                    at(b, s, w[1]),
                    at(a, s, w[1]),
                ]
            };
            out.quad(skin, side(i, j, 1.0));
            out.quad(skin, side(j, i, -1.0));
        }
        out.quad(
            skin,
            [
                at(j, -1.0, top),
                at(i, -1.0, top),
                at(i, 1.0, top),
                at(j, 1.0, top),
            ],
        );
        if high {
            let mut s = start;
            while s < len {
                if ((from + s) / JOINT).floor() % MARKERS == 0.0 {
                    let foot = run[j].lerp(run[i], s / len) + Vec3::Z * top.1;
                    let (u, v) = ((across(j) * 0.05).extend(0.0), Vec3::Z * 0.16);
                    for u in [u, -u] {
                        out.quad(m.marker, [foot - u, foot + u, foot + u + v, foot - u + v]);
                    }
                }
                s += JOINT;
            }
        }
        // A point on a side, `s` meters along.
        let on = |s: f32, side: f32, p: (f32, f32)| {
            at(j, side, p).lerp(at(i, side, p), s / len)
                + (across(j).lerp(across(i), s / len) * side * 0.004).extend(0.0)
        };
        let mut plate = |mat: Skin, s: [f32; 2], side: f32, lo: (f32, f32), hi: (f32, f32)| {
            let [a, b] = if side > 0.0 { [s[1], s[0]] } else { s };
            out.quad(
                mat,
                [
                    on(a, side, lo),
                    on(b, side, lo),
                    on(b, side, hi),
                    on(a, side, hi),
                ],
            );
        };
        let mut s = start;
        while s < len {
            for side in [1.0, -1.0] {
                for w in profile.windows(2) {
                    plate(skin.shaded(0.42), [s - 0.012, s + 0.012], side, w[0], w[1]);
                }
            }
            s += JOINT;
        }
        if reflectors(origin + run[j].truncate().as_dvec2()) {
            let lean = |z: f32| {
                let (a, b) = (profile[profile.len() - 3], profile[profile.len() - 2]);
                (a.0 + (b.0 - a.0) * (z - a.1) / (b.1 - a.1), z)
            };
            let hi = top.1 - REFLECTOR[2];
            let half = REFLECTOR[0] / 2.0;
            let mut mid = (start + JOINT / 2.0).rem_euclid(JOINT);
            while mid < len {
                for side in [1.0, -1.0] {
                    plate(
                        m.reflector.into(),
                        [mid - half, mid + half],
                        side,
                        lean(hi - REFLECTOR[1]),
                        lean(hi),
                    );
                }
                mid += JOINT;
            }
        }
        for (k, end, s) in [(j, j == 0, 1.0), (i, i == last, -1.0)] {
            if end {
                for w in profile.windows(2) {
                    out.quad(
                        skin,
                        [
                            at(k, s, w[0]),
                            at(k, -s, w[0]),
                            at(k, -s, w[1]),
                            at(k, s, w[1]),
                        ],
                    );
                }
            }
        }
    }
}

/// Ground between the directions of a freeway which is paved up to a barrier.
/// The map draws such roads a little too far apart.
pub struct Strip {
    corners: [Vec2; 4],
    lo: Vec2,
    hi: Vec2,
    pub surface: Surface,
}

impl Strip {
    pub fn covers(&self, p: Vec2) -> bool {
        p.cmpge(self.lo).all() && p.cmple(self.hi).all() && contains(&self.corners, p)
    }
}

/// Medians to pave in the tile at `origin`.
pub fn strips(b: &SurfaceBuilder, edges: &[EdgeIx], origin: DVec2) -> Vec<Strip> {
    let roads = roads(b, edges, origin);
    let mut out = Vec::new();
    for a in roads.iter().filter(|a| a.express && !a.reversible) {
        let mut before: Option<[Vec2; 2]> = None;
        for at in a.stations() {
            let n = at.left;
            let found = middle(&roads, a, &at, n, true);
            let now = found
                .filter(|f| f.opposed && f.gap > 0.0)
                .map(|f| [at.half - 0.05, at.half + f.gap + 0.05].map(|d| at.p + n * d))
                .map(|p| p.map(DVec2::as_vec2));
            if let (Some([p, q]), Some([r, s])) = (before, now) {
                let corners = [p, r, s, q];
                out.push(Strip {
                    corners,
                    lo: corners.into_iter().fold(Vec2::INFINITY, Vec2::min),
                    hi: corners.into_iter().fold(Vec2::NEG_INFINITY, Vec2::max),
                    surface: a.e.surface,
                });
            }
            before = now;
        }
    }
    out.retain(|s| s.hi.cmpge(Vec2::ZERO).all() && s.lo.cmple(Vec2::splat(512.0)).all());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: impl Fn(f32) -> (Vec2, Vec2), room: f32) -> Vec<Post> {
        let post = |k: u16| {
            let (p, left) = at(f32::from(k) * 6.0);
            Post {
                p: p.extend(0.0),
                left,
                room,
                part: 0,
                paved: false,
            }
        };
        (0..100).map(post).collect()
    }

    #[test]
    fn steps_become_tapers() {
        let y = |x: f32| if x > 300.0 { 3.0 } else { 0.0 };
        let mut points = line(|x| (Vec2::new(x, y(x)), Vec2::Y), 1.3);
        straighten(&mut points);
        for w in points.windows(2) {
            assert!((w[1].p.y - w[0].p.y).abs() < 0.3);
        }
        for q in &points {
            assert!((q.p.y - y(q.p.x)).abs() < 1.6);
        }
    }

    #[test]
    fn pieces_drawn_from_both_directions_join() {
        let run = |points| Run {
            points,
            road: 0,
            opposed: true,
        };
        let near = run(line(|x| (Vec2::new(x, 0.0), Vec2::Y), 1.0));
        let far = run(line(|x| (Vec2::new(x + 600.0, 0.0), Vec2::Y), 1.0));
        let (back, home) = (far.turned(), near.turned());
        assert_eq!(follow(&[near, back]), Some((0, 1, Some(End::Last))));
        assert_eq!(follow(&[home, far]), Some((0, 1, Some(End::First))));
    }

    #[test]
    fn curves_keep_their_place() {
        const R: f32 = 400.0;
        let at = |s: f32| (Vec2::from_angle(s / R) * R, -Vec2::from_angle(s / R));
        let mut points = line(at, 2.0);
        straighten(&mut points);
        for q in &points {
            assert!((q.p.truncate().length() - R).abs() < 0.1);
        }
    }
}
