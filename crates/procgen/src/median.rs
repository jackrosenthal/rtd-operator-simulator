//! Concrete barriers between the roadways of a freeway.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{EdgeIx, LaneKind, RoadClass, RoadEdge, Surface};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::Ribbon;

use crate::drape::Drape;
use crate::kit::{Builder, Skin, contains};
use crate::paint::GroundMaterials;

/// Widest strip between the shoulders which holds a barrier instead of grass.
pub const NARROW: f64 = 2.6;
/// The same between express lanes, which always have a barrier.
const EXPRESS: f64 = 8.0;
/// The same beside reversible lanes, which have barriers on both sides.
const WALLED: f64 = 7.0;
/// Narrower roads overlap by mistake.
const OVERLAP: f64 = -2.0;
/// Least room for a barrier between the lanes.
const LEAST: f64 = 1.0;
/// The same between roads which run the same way.  Express lanes with a painted
/// buffer have less.
const SHOULDERS: f64 = 3.5;
const STEP: f64 = 6.0;
/// Shorter pieces stand only where the whole road is that short.
const SHORT: f64 = 25.0;
/// Longest breaks to close between pieces which line up, where the lanes change:
/// between opposite directions, and between roads which run the same way.
const BREAK: [f32; 2] = [45.0, 12.0];

/// The direction whose traffic draws the barrier for both.  Few freeways here
/// run square to this.
const AXIS: DVec2 = DVec2::new(0.42, 0.91);

struct Road<'a> {
    e: &'a RoadEdge,
    r: Ribbon,
    part: u32,
    /// Lanes which run both ways by the time of day.
    reversible: bool,
    express: bool,
    /// Widths of the shoulders on the right and on the left.
    shoulders: [f64; 2],
}

impl Road<'_> {
    /// Points every few meters, with half the width, the direction to the left,
    /// and the height.
    fn stations(&self) -> impl Iterator<Item = (DVec2, f64, DVec2, f64)> {
        let r = &self.r;
        (1..r.p.len()).flat_map(move |i| {
            let count = (r.p[i].distance(r.p[i - 1]) / STEP).ceil().max(1.0) as usize;
            (usize::from(i > 1)..=count).map(move |k| {
                let t = k as f64 / count as f64;
                let mix = |v: &[f64]| v[i - 1] + (v[i] - v[i - 1]) * t;
                (
                    r.p[i - 1].lerp(r.p[i], t),
                    mix(&r.half),
                    r.n[i - 1].lerp(r.n[i], t).normalize_or_zero(),
                    mix(&r.z),
                )
            })
        })
    }
}

fn freeway(e: &RoadEdge) -> bool {
    e.class == RoadClass::Motorway && !e.link && !e.tunnel
}

/// A piece of barrier.
struct Run {
    points: Vec<Vec3>,
    /// The road beside, by position.
    road: usize,
    /// Stands between opposite directions.
    opposed: bool,
}

/// Where a barrier fits beside a road.
struct Middle {
    at: DVec2,
    /// Between the pavement of both roads.
    gap: f64,
    /// The other road runs the other way.
    opposed: bool,
}

/// Where the barrier stands beside the point `p` of a road, midway between the
/// lanes of both.  Without `draws`, traffic from the other direction does not count.
fn middle(
    roads: &[Road],
    a: &Road,
    p: DVec2,
    half: f64,
    n: DVec2,
    left: bool,
    draws: bool,
) -> Option<Middle> {
    let reach = half + EXPRESS + 15.0;
    let d = if left { -n.perp() } else { n.perp() };
    let mut best: Option<(f64, f64, f64, &Road)> = None;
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
            best = Some((at, theirs, along, o));
        }
    }
    let (at, theirs, along, o) = best?;
    let gap = at - theirs - half;
    let most = if a.reversible {
        WALLED
    } else if a.express && o.express && along < 0.0 {
        EXPRESS
    } else {
        NARROW
    };
    let fits = (OVERLAP..most).contains(&gap);
    let inner = (
        half - a.shoulders[usize::from(left)],
        at - theirs + o.shoulders[usize::from(left == (along < 0.0))],
    );
    let room = inner.1 - inner.0;
    let parted = room > LEAST
        && (a.reversible || !o.reversible && if along < 0.0 { draws } else { room > SHOULDERS });
    (parted && fits && a.part == o.part).then(|| Middle {
        at: p + n * (inner.0 + inner.1) / 2.0,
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
                shoulders: [e.lanes.last(), e.lanes.first()].map(|l| {
                    l.filter(|l| l.kind == LaneKind::Shoulder)
                        .map_or(0.0, |l| l.width.into())
                }),
            }
        })
        .collect()
}

pub fn build(
    out: &mut Builder,
    b: &SurfaceBuilder,
    edges: &[EdgeIx],
    drapes: &[(u32, Drape)],
    origin: DVec2,
    m: &GroundMaterials,
) {
    let roads = roads(b, edges, origin);
    let ground = |part: u32, p: Vec3| {
        let drape = &drapes.iter().find(|d| d.0 == part)?.1;
        drape.ground(p.truncate()).map(|g| g.0)
    };
    for run in runs(&roads, |part| drapes.iter().any(|d| d.0 == part), ground) {
        let a = &roads[run.road];
        let new = a.express && !a.reversible && a.e.surface == Surface::Concrete;
        barrier(out, &run.points, if new { HIGH } else { LOW }, origin, m);
    }
}

/// Where the barriers around the tile at `origin` run.
pub fn lines(b: &SurfaceBuilder, origin: DVec2) -> Vec<Vec<Vec3>> {
    let edges = b.edges_within(origin - 40.0, origin + 552.0);
    let runs = runs(&roads(b, &edges, origin), |_| true, |_, p| Some(p.z));
    runs.into_iter().map(|r| r.points).collect()
}

/// Barriers beside the roads whose part of the surface `has` a sheet.  `ground`
/// gives the height of a part's sheet.
fn runs(
    roads: &[Road],
    has: impl Fn(u32) -> bool,
    ground: impl Fn(u32, Vec3) -> Option<f32>,
) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (road, a) in roads.iter().enumerate().filter(|r| has(r.1.part)) {
        for side in if a.reversible {
            &[1.0, -1.0][..]
        } else {
            &[1.0]
        } {
            let mut run = Run::new(road);
            for (at, half, left, z) in a.stations() {
                let n = left * *side;
                let draws = a.reversible || n.perp().dot(AXIS) < 0.0;
                let found = middle(roads, a, at, half, n, *side > 0.0, draws);
                let Some(Middle { at: q, opposed, .. }) = found else {
                    runs.push(std::mem::replace(&mut run, Run::new(road)));
                    continue;
                };
                let q = q.as_vec2().extend(z as f32);
                let ground = ground(a.part, q);
                // Decks apart from each other have parapets instead.
                if a.e.bridge && ground.is_none() && here(q.truncate()) {
                    runs.push(std::mem::replace(&mut run, Run::new(road)));
                    continue;
                }
                run.points.push(q.with_z(ground.unwrap_or(q.z)));
                run.opposed = opposed;
            }
            runs.push(run);
        }
    }
    runs.retain(|r| r.points.len() > 1);
    let paved = |r: &Run, a: Vec3, b: Vec3| {
        let count = (a.distance(b) / STEP as f32).ceil() as usize;
        (1..count).all(|k| {
            let q = a.lerp(b, k as f32 / count as f32);
            !here(q.truncate()) || ground(roads[r.road].part, q).is_some()
        })
    };
    while let Some((i, j)) = follow(&runs, paved) {
        let next = runs[j].points.clone();
        runs[i].points.extend(next);
        runs.remove(j);
    }
    runs.retain(|r| r.len() >= SHORT.min(roads[r.road].r.len() * 0.9) as f32);
    runs
}

/// Two pieces of which the second goes on where the first ends.
fn follow(runs: &[Run], paved: impl Fn(&Run, Vec3, Vec3) -> bool) -> Option<(usize, usize)> {
    let mut best: Option<(f32, usize, usize)> = None;
    for (i, a) in runs.iter().enumerate() {
        let (end, way) = (a.points[a.points.len() - 1], a.heading(a.points.len() - 1));
        for (j, b) in runs.iter().enumerate() {
            let to = b.points[0] - end;
            let (along, aside) = (to.truncate().dot(way), to.truncate().perp_dot(way).abs());
            if i != j
                && a.opposed == b.opposed
                && (0.0..BREAK[usize::from(!a.opposed)]).contains(&along)
                && aside < 1.5 + along * 0.1
                && to.z.abs() < 1.0 + along * 0.1
                && b.heading(1).dot(way) > 0.97
                && best.is_none_or(|o| along < o.0)
                && paved(a, end, b.points[0])
            {
                best = Some((along, i, j));
            }
        }
    }
    best.map(|b| (b.1, b.2))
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
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// Direction into the point `i`.
    fn heading(&self, i: usize) -> Vec2 {
        let d = self.points[i] - self.points[i - 1];
        d.truncate().normalize_or_zero()
    }
}

/// Whether the tile holds `p`.
fn here(p: Vec2) -> bool {
    p.cmpge(Vec2::ZERO).all() && p.cmplt(Vec2::splat(512.0)).all()
}

/// One side from the foot to the top, as half widths and heights.
type Profile = &'static [(f32, f32)];
/// CDOT's Type 7, 32 inches high, which stands on most freeways.
const LOW: Profile = &[(0.3, -0.1), (0.3, 0.08), (0.19, 0.33), (0.11, 0.81)];
/// Type 9, 42 inches high, as on the rebuilt part of US 36.
const HIGH: Profile = &[(0.3, -0.1), (0.1, 1.07)];

/// Meters between joints.
const JOINT: f32 = 6.1;
/// Width and height of a reflector, and the drop from the top.
const REFLECTOR: [f32; 3] = [0.75, 0.15, 0.09];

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

fn barrier(out: &mut Builder, run: &[Vec3], profile: Profile, origin: DVec2, m: &GroundMaterials) {
    let skin = Skin::from(m.barrier);
    let last = run.len().saturating_sub(1);
    let across = |i: usize| {
        let d = run[(i + 1).min(last)] - run[i.saturating_sub(1)];
        d.truncate().normalize_or(Vec2::X).perp()
    };
    let at = |i: usize, side: f32, (x, z): (f32, f32)| run[i] + (across(i) * side * x).extend(z);
    let top = profile[profile.len() - 1];
    let mut next = JOINT / 2.0;
    for i in 1..run.len() {
        let j = i - 1;
        let len = run[i].distance(run[j]);
        let start = next;
        next += ((len - next) / JOINT).ceil().max(0.0) * JOINT - len;
        if !here(run[i].midpoint(run[j]).truncate()) {
            continue;
        }
        for w in profile.windows(2) {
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
                let (a, b) = (profile[profile.len() - 2], top);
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
        for (at, half, n, _) in a.stations() {
            let found = middle(&roads, a, at, half, n, true, n.perp().dot(AXIS) < 0.0);
            let now = found
                .filter(|f| f.opposed && f.gap > 0.0)
                .map(|f| [at + n * (half - 0.05), at + n * (half + f.gap + 0.05)])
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
