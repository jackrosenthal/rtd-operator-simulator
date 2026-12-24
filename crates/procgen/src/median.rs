//! Concrete barriers between the roadways of a freeway.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{EdgeIx, LaneKind, RoadClass, RoadEdge};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::Ribbon;

use crate::drape::Drape;
use crate::kit::{Builder, Skin};
use crate::paint::GroundMaterials;

/// Widest strip between the shoulders which holds a barrier instead of grass.
pub const NARROW: f64 = 2.6;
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
/// One slope from the foot to the top, as half widths and heights.
const FOOT: (f32, f32) = (0.3, -0.1);
const TOP: (f32, f32) = (0.1, 0.92);

/// The direction whose traffic draws the barrier for both.  Few freeways here
/// run square to this.
const AXIS: DVec2 = DVec2::new(0.42, 0.91);

struct Road<'a> {
    e: &'a RoadEdge,
    r: Ribbon,
    part: u32,
    /// Lanes which run both ways by the time of day.
    reversible: bool,
    /// Widths of the shoulders on the right and on the left.
    shoulders: [f64; 2],
}

fn freeway(e: &RoadEdge) -> bool {
    e.class == RoadClass::Motorway && !e.link && !e.tunnel
}

/// Where the barrier stands beside the point `p` of a road: midway between the
/// lanes of both.  Without `draws`, traffic from the other direction does not
/// count.
fn middle(
    roads: &[Road],
    a: &Road,
    p: DVec2,
    half: f64,
    n: DVec2,
    left: bool,
    draws: bool,
) -> Option<DVec2> {
    let reach = half + NARROW + 15.0;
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
    let most = if a.reversible { WALLED } else { NARROW };
    let fits = (OVERLAP..most).contains(&gap);
    let inner = (
        half - a.shoulders[usize::from(left)],
        at - theirs + o.shoulders[usize::from(left == (along < 0.0))],
    );
    let room = inner.1 - inner.0;
    let parted = room > LEAST
        && (a.reversible || !o.reversible && if along < 0.0 { draws } else { room > SHOULDERS });
    (parted && fits && a.part == o.part).then(|| p + n * (inner.0 + inner.1) / 2.0)
}

pub fn build(
    out: &mut Builder,
    b: &SurfaceBuilder,
    edges: &[EdgeIx],
    drapes: &[(u32, Drape)],
    origin: DVec2,
    m: &GroundMaterials,
) {
    let roads: Vec<Road> = edges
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
                shoulders: [e.lanes.last(), e.lanes.first()].map(|l| {
                    l.filter(|l| l.kind == LaneKind::Shoulder)
                        .map_or(0.0, |l| l.width.into())
                }),
            }
        })
        .collect();
    for a in &roads {
        let Some((_, drape)) = drapes.iter().find(|d| d.0 == a.part) else {
            continue;
        };
        let (p, r) = (&a.r.p, &a.r);
        for side in if a.reversible {
            &[1.0, -1.0][..]
        } else {
            &[1.0]
        } {
            let least = SHORT.min(r.len() * 0.9) as f32;
            let mut run: Vec<Vec3> = Vec::new();
            for i in 1..p.len() {
                let count = (p[i].distance(p[i - 1]) / STEP).ceil().max(1.0) as usize;
                for k in usize::from(i > 1)..=count {
                    let t = k as f64 / count as f64;
                    let mix = |v: &[f64]| v[i - 1] + (v[i] - v[i - 1]) * t;
                    let n = r.n[i - 1].lerp(r.n[i], t).normalize_or_zero() * *side;
                    let draws = a.reversible || n.perp().dot(AXIS) < 0.0;
                    let at = p[i - 1].lerp(p[i], t);
                    let found = middle(&roads, a, at, mix(&r.half), n, *side > 0.0, draws);
                    let Some(q) = found else {
                        barrier(out, &run, least, m);
                        run.clear();
                        continue;
                    };
                    let q = q.as_vec2();
                    let ground = drape.ground(q).map(|g| g.0);
                    // Decks apart from each other have parapets instead.
                    if a.e.bridge && ground.is_none() && here(q) {
                        barrier(out, &run, least, m);
                        run.clear();
                        continue;
                    }
                    let z = ground.unwrap_or(mix(&r.z) as f32);
                    run.push(q.extend(z));
                }
            }
            barrier(out, &run, least, m);
        }
    }
}

/// Whether the tile holds `p`.
fn here(p: Vec2) -> bool {
    p.cmpge(Vec2::ZERO).all() && p.cmplt(Vec2::splat(512.0)).all()
}

fn barrier(out: &mut Builder, run: &[Vec3], least: f32, m: &GroundMaterials) {
    if run.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() < least {
        return;
    }
    let skin = Skin::from(m.wall).shaded(1.3);
    let last = run.len().saturating_sub(1);
    let across = |i: usize| {
        let d = run[(i + 1).min(last)] - run[i.saturating_sub(1)];
        d.truncate().normalize_or(Vec2::X).perp()
    };
    let at = |i: usize, side: f32, (x, z): (f32, f32)| run[i] + (across(i) * side * x).extend(z);
    for i in 1..run.len() {
        let j = i - 1;
        if !here(run[i].midpoint(run[j]).truncate()) {
            continue;
        }
        out.quad(
            skin,
            [
                at(i, 1.0, FOOT),
                at(j, 1.0, FOOT),
                at(j, 1.0, TOP),
                at(i, 1.0, TOP),
            ],
        );
        out.quad(
            skin,
            [
                at(j, -1.0, FOOT),
                at(i, -1.0, FOOT),
                at(i, -1.0, TOP),
                at(j, -1.0, TOP),
            ],
        );
        out.quad(
            skin,
            [
                at(j, -1.0, TOP),
                at(i, -1.0, TOP),
                at(i, 1.0, TOP),
                at(j, 1.0, TOP),
            ],
        );
        for (k, end, s) in [(j, j == 0, 1.0), (i, i == last, -1.0)] {
            if end {
                out.quad(
                    skin,
                    [
                        at(k, s, FOOT),
                        at(k, -s, FOOT),
                        at(k, -s, TOP),
                        at(k, s, TOP),
                    ],
                );
            }
        }
    }
}
