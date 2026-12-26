//! Guardrail, barriers, delineators, and curve signs beside mountain roads,
//! by the rules that put them there: how far the land falls away, and how
//! slowly a curve has to be taken.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{EdgeIx, LineKind, NodeIx, RoadClass, RoadEdge};
use rtd_render::Surface;
use rtd_world::surface::ribbon::{continuation, street};
use rtd_world::surface::{Ground, Level, SurfaceBuilder};
use rtd_world::{Obstacle, ObstacleKind};

use super::{Item, Site, canyon};
use crate::TileInput;
use crate::buildings::district::{District, district};
use crate::kit::{Builder, Color, Frame, Skin, rgb, segment, skip};

/// Between the places where the rules look at the land.
const STEP: f64 = 4.0;
/// From the pavement to the face of the rail.
const OFFSET: f32 = 0.8;
/// Shorter runs are left out, and shorter gaps are closed.
const LEAST: usize = 5;
/// Meters of road before and after an edge which decide on signs.
const AROUND: f64 = 170.0;

/// Steel that weathers to brown.
const WEATHERED: Color = rgb(0x5b4030);
const TIMBER: Color = rgb(0x6b5a48);
/// Top of a concrete barrier.
const HIGH: f32 = 0.86;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Guard {
    Open,
    Rail,
    /// Concrete, where the land falls away at once.
    Wall,
}

/// One side of the road at one place.
#[derive(Clone, Copy)]
struct Spot {
    foot: Vec3,
    /// Away from the road.
    out: Vec2,
    guard: Guard,
    /// Nothing may stand here, e.g., on a driveway.
    clear: bool,
}

pub(super) fn build(s: &mut Site) {
    if !foothills(s.input.tile.id) {
        return;
    }
    // The tile lists only the roads that start there.
    for (i, e) in s.input.roads.edges.iter().enumerate() {
        if !lined(s.input.tile.id, e) {
            continue;
        }
        let chain = Chain::new(s.input, EdgeIx(i as u32));
        for side in [1.0f32, -1.0] {
            let mut spots = chain.spots(s.input, side);
            settle(&mut spots);
            guards(s, &spots, side);
            delineators(s, &chain, &spots, side);
        }
        signs(s, &chain, e);
    }
}

/// The rails and barriers which `build` draws.
pub(crate) fn solids(input: &TileInput, builder: &SurfaceBuilder) -> Vec<Obstacle> {
    let id = input.tile.id;
    let mut out = Vec::new();
    if !foothills(id) {
        return out;
    }
    let origin = id.origin();
    for ix in builder.edges_within(origin - STEP, origin + TILE_SIZE + STEP) {
        if !lined(id, &input.roads.edges[ix.ix()]) {
            continue;
        }
        let chain = Chain::new(input, ix);
        for side in [1.0f32, -1.0] {
            let mut spots = chain.spots(input, side);
            settle(&mut spots);
            for run in runs(id, &spots, side) {
                out.extend(run.path.windows(2).filter_map(|w| run.solid(w[0], w[1])));
            }
        }
    }
    out
}

fn foothills(id: TileId) -> bool {
    district((id.origin() + TILE_SIZE / 2.0).as_vec2()) == District::Foothills
}

/// Whether a tile has a part of a road which may need rails.
fn lined(id: TileId, e: &RoadEdge) -> bool {
    let low = id.origin().as_vec2() - STEP as f32;
    let high = low + (TILE_SIZE + 2.0 * STEP) as f32;
    let here = |p: &[f32; 3]| {
        let p = Vec2::new(p[0], p[1]);
        p.cmpge(low).all() && p.cmplt(high).all()
    };
    street(e.class) && !e.bridge && !e.tunnel && !e.link && e.points.iter().any(here)
}

/// An edge, with the road that leads up to and away from the edge.
struct Chain {
    p: Vec<DVec2>,
    z: Vec<f64>,
    s: Vec<f64>,
    /// Part of the length which is the edge.
    own: (f64, f64),
    half: f32,
    /// Highways, not the roads which branch off.
    major: bool,
}

impl Chain {
    fn new(input: &TileInput, ix: EdgeIx) -> Self {
        let roads = input.roads;
        let e = &roads.edges[ix.ix()];
        let points = |e: &RoadEdge| -> Vec<Vec3> { e.points.iter().map(|&p| p.into()).collect() };
        // Points that lead away from a node.
        let grow = |node: NodeIx| {
            let (mut out, mut at, mut here, mut len) = (Vec::new(), node, ix, 0.0);
            while len < AROUND {
                let Some(next) = continuation(roads, here, at) else {
                    break;
                };
                let n = &roads.edges[next.ix()];
                let mut p = points(n);
                if n.from == at {
                    at = n.to;
                } else {
                    p.reverse();
                    at = n.from;
                }
                len += p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() as f64;
                out.extend_from_slice(&p[1..]);
                here = next;
                if here == ix {
                    break;
                }
            }
            out
        };
        let mut all = grow(e.from);
        all.reverse();
        let first = all.len();
        all.extend(points(e));
        let last = all.len() - 1;
        all.extend(grow(e.to));
        let mut s = vec![0.0];
        for w in all.windows(2) {
            s.push(s[s.len() - 1] + f64::from(w[0].truncate().distance(w[1].truncate())));
        }
        Self {
            own: (s[first], s[last]),
            p: all.iter().map(|p| p.truncate().as_dvec2()).collect(),
            z: all.iter().map(|p| p.z.into()).collect(),
            s,
            half: e.width() / 2.0,
            major: e.class < RoadClass::Secondary,
        }
    }

    fn at(&self, s: f64) -> (DVec2, f64) {
        let i = self
            .s
            .partition_point(|&x| x <= s)
            .clamp(1, self.s.len() - 1);
        let t = (s - self.s[i - 1]) / (self.s[i] - self.s[i - 1]).max(1e-6);
        let t = t.clamp(0.0, 1.0);
        let z = self.z[i - 1] + (self.z[i] - self.z[i - 1]) * t;
        (self.p[i - 1].lerp(self.p[i], t), z)
    }

    fn direction(&self, s: f64) -> DVec2 {
        (self.at(s + 3.0).0 - self.at(s - 3.0).0).normalize_or(DVec2::X)
    }

    /// Turn per meter, positive to the left.
    fn curvature(&self, s: f64) -> f64 {
        const SPAN: f64 = 15.0;
        let (a, b) = (self.direction(s - SPAN), self.direction(s + SPAN));
        a.angle_to(b) / (2.0 * SPAN)
    }

    /// Edge of the pavement on one side, and the direction away from the road.
    fn edge(&self, input: &TileInput, s: f64, side: f32) -> Option<(Vec3, Vec2)> {
        let (p, z) = self.at(s);
        let out = (self.direction(s).perp() * f64::from(side)).as_vec2();
        let mut hit = None;
        for k in 0..12 {
            let q = p.as_vec2() + out * (self.half + 0.25 * k as f32);
            let h = input.surface.at(q.as_dvec2(), z, 1.5)?;
            hit = Some(q.extend(h.z as f32));
            if !matches!(h.ground, Ground::Road(_) | Ground::Gutter) {
                break;
            }
        }
        hit.map(|q| (q, out))
    }

    fn spots(&self, input: &TileInput, side: f32) -> Vec<Option<Spot>> {
        /// Mapped rails miss the pavement's edge by up to this many meters.
        const MISS: f32 = 4.0;
        let mapped: Vec<[Vec2; 2]> = input
            .tile
            .lines
            .iter()
            .filter(|l| input.surface.surveyed && l.kind == LineKind::GuardRail)
            .flat_map(|l| l.points.windows(2))
            .map(|w| [w[0], w[1]].map(|p| Vec2::new(p[0], p[1])))
            .collect();
        let railed = |p: Vec2| mapped.iter().any(|[a, b]| segment(p, *a, *b).0 < MISS);
        let (a, b) = self.own;
        let n = ((b - a) / STEP).round().max(1.0);
        (0..=n as usize)
            .map(|i| {
                let s = a + (b - a) * i as f64 / n;
                let (edge, out) = self.edge(input, s, side)?;
                let at = |o: f32| {
                    let q = edge.truncate() + out * o;
                    let h = input.surface.at(q.as_dvec2(), edge.z.into(), 40.0)?;
                    Some((h.z as f32, h.ground, h.level))
                };
                let (z, ground, level) = at(OFFSET)?;
                let open = matches!(ground, Ground::Shoulder | Ground::Land(_));
                let fall = |o: f32| at(o).map_or(0.0, |h| edge.z - h.0);
                // Where rock stands close on the other side, the road has no room
                // for a rail that gives.
                let across = -2.0 * self.half - 9.0;
                let tight = (fall(8.0) > 1.2 || fall(15.0) > 2.0) && fall(across) < -5.0;
                let seen = self.major.then(|| canyon::guard(edge.truncate(), out));
                let guard = if let Some(seen) = seen.flatten() {
                    seen
                } else if fall(3.2) > 1.8 && fall(7.0) > 4.0 || tight {
                    Guard::Wall
                } else if fall(4.5) > 1.1 || fall(8.0) > 2.4 || railed(edge.truncate()) {
                    Guard::Rail
                } else {
                    Guard::Open
                };
                // The barrier at the mouth stands between the road and a path.
                let path = matches!(ground, Ground::Path | Ground::Sidewalk);
                let walled = path && seen.flatten() == Some(Guard::Wall);
                let foot = (edge.truncate() + out * OFFSET).extend(z);
                Some(Spot {
                    foot,
                    out,
                    guard,
                    clear: !(open || walled) || level != Level::Base,
                })
            })
            .collect()
    }
}

/// Closes short gaps, and drops short runs.
fn settle(spots: &mut [Option<Spot>]) {
    let kinds = |s: &[Option<Spot>]| -> Vec<Guard> {
        s.iter()
            .map(|s| s.map_or(Guard::Open, |s| s.guard))
            .collect()
    };
    // `beside` holds for the spots before and after a run to change.
    let mut change = |least: usize, of: fn(Guard) -> bool, beside: fn(Guard) -> bool, to| {
        let k = kinds(spots);
        let mut i = 0;
        while i < k.len() {
            let mut j = i;
            while j < k.len() && of(k[j]) == of(k[i]) {
                j += 1;
            }
            // What goes on past the end of the edge or the tile is unknown.
            let known = |i: usize| spots.get(i).is_some_and(Option::is_some);
            let inside = i > 0 && known(i - 1) && known(j) && beside(k[i - 1]) && beside(k[j]);
            if of(k[i]) && inside && j - i < least {
                for s in spots[i..j].iter_mut().flatten() {
                    s.guard = to;
                }
            }
            i = j;
        }
    };
    let open = |g: Guard| g == Guard::Open;
    let rail = |g: Guard| g == Guard::Rail;
    let wall = |g: Guard| g == Guard::Wall;
    change(LEAST * 2, open, |_| true, Guard::Rail);
    change(LEAST, |g| g != Guard::Open, |_| true, Guard::Open);
    change(LEAST * 3, rail, wall, Guard::Wall);
    change(LEAST * 2, wall, |_| true, Guard::Rail);
}

fn guards(s: &mut Site, spots: &[Option<Spot>], side: f32) {
    for Run { wall, path } in runs(s.input.tile.id, spots, side) {
        let path: Vec<Vec3> = path.iter().map(|&p| s.local(p)).collect();
        if wall {
            barrier(&mut s.near, &path, true);
            barrier(&mut s.far, &path, false);
        } else {
            rail(&mut s.near, &path, true);
            rail(&mut s.far, &path, false);
        }
    }
}

/// A rail, or a barrier of concrete.  The road is to the right.
struct Run {
    wall: bool,
    path: Vec<Vec3>,
}

impl Run {
    /// The piece between two points of the path.
    fn solid(&self, a: Vec3, b: Vec3) -> Option<Obstacle> {
        /// Half the width of a barrier at the height of a bus's body.
        const HALF: f64 = 0.2;
        let rail = Obstacle::line(LineKind::GuardRail, a.as_dvec3(), b.as_dvec3())?;
        Some(if self.wall {
            Obstacle {
                radius: HALF,
                z: (rail.z.0, f64::from(a.z.max(b.z) + HIGH)),
                kind: ObstacleKind::Barrier,
                ..rail
            }
        } else {
            rail
        })
    }
}

/// The rails and barriers inside a tile.
fn runs(tile: TileId, spots: &[Option<Spot>], side: f32) -> Vec<Run> {
    let mut out = Vec::new();
    let mut run: Vec<Spot> = Vec::new();
    let mut end = |run: &mut Vec<Spot>| {
        if run.len() > 1 {
            if side < 0.0 {
                run.reverse();
            }
            out.push(Run {
                wall: run[0].guard == Guard::Wall,
                path: run.iter().map(|p| p.foot).collect(),
            });
        }
        run.clear();
    };
    // Runs meet the neighboring tile's at the border.
    let border = |last: Spot, before: Spot| {
        let d = (last.foot - before.foot).as_dvec3();
        let p = last.foot.truncate().as_dvec2() - tile.origin();
        let to = |p: f64, d: f64| match d {
            0.0 => f64::MAX,
            _ => (if d > 0.0 { TILE_SIZE } else { 0.0 } - p) / d,
        };
        let t = to(p.x, d.x).min(to(p.y, d.y));
        let foot = last.foot + (d * t.max(0.0)).as_vec3();
        (t < 1.5).then_some(Spot { foot, ..last })
    };
    let mut cut = false;
    for (i, spot) in spots.iter().enumerate() {
        if run.len() == 2 && cut {
            run.splice(0..0, border(run[0], run[1]));
            cut = false;
        }
        if run.is_empty() {
            cut = i > 0 && spots[i - 1].is_none();
        }
        if spot.is_none()
            && let [.., before, last] = run[..]
        {
            run.extend(border(last, before));
        }
        let here = spot.filter(|p| {
            p.guard != Guard::Open
                && !p.clear
                && TileId::containing(p.foot.truncate().as_dvec2()) == tile
        });
        match here {
            Some(p) if run.last().is_none_or(|l| l.guard == p.guard) => run.push(p),
            Some(p) => {
                // One kind runs into the other without a gap.
                let last = run[run.len() - 1].guard;
                run.push(Spot { guard: last, ..p });
                end(&mut run);
                run.push(p);
            }
            None => end(&mut run),
        }
    }
    end(&mut run);
    out
}

/// Steel beams on timber posts, brown with age.  The road is to the right of
/// the path's direction.
fn rail(b: &mut Builder, path: &[Vec3], fine: bool) {
    let steel = Skin::new(Surface::MetalPainted.into(), WEATHERED);
    let wood = Skin::new(Surface::SidingWood.into(), TIMBER);
    const BEAM: [(f32, f32); 5] = [
        (0.40, 0.0),
        (0.48, 0.08),
        (0.56, 0.02),
        (0.64, 0.08),
        (0.72, 0.0),
    ];
    let flat = [BEAM[0], BEAM[4]];
    let shape: &[(f32, f32)] = if fine { &BEAM } else { &flat };
    for w in path.windows(2) {
        let f = Frame::wall(w[0], w[1]);
        for p in shape.windows(2) {
            let at = |v: Vec3, q: (f32, f32)| v + Vec3::Z * q.0 + f.n * q.1;
            let q = [
                at(w[0], p[0]),
                at(w[1], p[0]),
                at(w[1], p[1]),
                at(w[0], p[1]),
            ];
            b.quad(steel, q);
            b.quad(steel, [q[1], q[0], q[3], q[2]]);
        }
        if !fine {
            continue;
        }
        for t in [0.25, 0.75] {
            let p = w[0].lerp(w[1], t) - f.n * 0.14;
            let f = Frame { o: p, ..f };
            b.bar(wood, &f, -0.09, 0.09, -0.5, 0.74, -0.1, 0.1, skip::BOTTOM);
        }
    }
}

/// Barrier of concrete, cast in place.
fn barrier(b: &mut Builder, path: &[Vec3], fine: bool) {
    let skin = Skin::new(Surface::ConcreteWall.into(), rgb(0xd9cdbb));
    // Out from the middle, and up.
    let near: &[(f32, f32)] = if fine {
        &[(0.3, -0.4), (0.3, 0.08), (0.17, 0.3), (0.1, HIGH)]
    } else {
        &[(0.3, -0.2), (0.1, HIGH)]
    };
    for w in path.windows(2) {
        let f = Frame::wall(w[0], w[1]);
        let at = |v: Vec3, (o, up): (f32, f32), k: f32| v + Vec3::Z * up + f.n * o * k;
        for p in near.windows(2) {
            for (k, i, j) in [(1.0, 0, 1), (-1.0, 1, 0)] {
                b.quad(
                    skin,
                    [
                        at(w[i], p[0], k),
                        at(w[j], p[0], k),
                        at(w[j], p[1], k),
                        at(w[i], p[1], k),
                    ],
                );
            }
        }
        let top = near[near.len() - 1];
        b.quad(
            skin,
            [
                at(w[0], top, 1.0),
                at(w[1], top, 1.0),
                at(w[1], top, -1.0),
                at(w[0], top, -1.0),
            ],
        );
    }
}

/// Posts that mark the road's edge for plows, where no rail does.
fn delineators(s: &mut Site, chain: &Chain, spots: &[Option<Spot>], side: f32) {
    const EVERY: f64 = 64.0;
    let (a, b) = chain.own;
    let tile = s.input.tile.id;
    for (i, spot) in spots.iter().enumerate() {
        let at = a + (b - a) * i as f64 / (spots.len() - 1).max(1) as f64;
        let phase = if side > 0.0 { EVERY / 2.0 } else { 0.0 };
        let due = ((at - a + phase) / EVERY).fract() * EVERY < STEP;
        let Some(p) = spot.filter(|p| due && p.guard == Guard::Open && !p.clear) else {
            continue;
        };
        let foot = p.foot + (p.out * 0.9).extend(0.0);
        if TileId::containing(foot.truncate().as_dvec2()) != tile {
            continue;
        }
        // Drivers on this side see the face.
        let d = -chain.direction(at) * f64::from(-side);
        let foot = s.stand(foot.to_array());
        s.add(Item::EdgePost, foot, d.y.atan2(d.x) as f32);
    }
}

/// Speed in miles per hour that a curve allows with some comfort, in steps of
/// 5, by the radius in meters.
fn advised(radius: f64) -> u8 {
    let v = (9.81 * radius * 0.2).sqrt() * 2.237;
    ((v / 5.0).floor() * 5.0).clamp(10.0, 60.0) as u8
}

/// Chevrons around sharp curves, and a warning before.
fn signs(s: &mut Site, chain: &Chain, e: &RoadEdge) {
    const CHEVRONS: f64 = 24.0;
    /// Distance of the warning from the curve.
    const AHEAD: f64 = 75.0;
    let limit = f64::from(e.speed_limit) * 2.237;
    let tile = s.input.tile.id;
    let (a, b) = chain.own;
    let total = chain.s[chain.s.len() - 1];
    let sharp = |k: f64| k.abs() > 1e-4 && f64::from(advised(1.0 / k.abs())) <= limit - 5.0;
    let put = |s: &mut Site, at: f64, side: f32, out: f32, item: Item, face: DVec2| {
        let Some((edge, n)) = chain.edge(s.input, at, side) else {
            return;
        };
        let p = edge.truncate() + n * out;
        let Some(h) = s.input.surface.at(p.as_dvec2(), edge.z.into(), 5.0) else {
            return;
        };
        // Signs stand on shoulders and slopes, and not in a pullout.
        if !matches!(h.ground, Ground::Shoulder | Ground::Land(_))
            || TileId::containing(p.as_dvec2()) != tile
        {
            return;
        }
        // Above a drop, the barrier in front hides where the post ends.
        let foot = (h.z as f32).max(edge.z - 0.2);
        s.add(item, p.extend(foot), face.y.atan2(face.x) as f32);
    };
    let count = ((b - a) / CHEVRONS).floor() as usize;
    for i in 0..count {
        let at = a + (i as f64 + 0.5) * (b - a) / count as f64;
        let k = chain.curvature(at);
        if !sharp(k) {
            continue;
        }
        // Outside of the curve, facing the traffic that arrives there.
        let side = if k > 0.0 { -1.0 } else { 1.0 };
        let d = chain.direction(at);
        for (way, left) in [(-1.0, k > 0.0), (1.0, k < 0.0)] {
            let face = DVec2::from_angle(-way * k.signum() * 0.25).rotate(d * way);
            put(s, at, side, 1.5, Item::Chevron { left }, face);
        }
    }
    // Each way sees the start of a curve first.
    for way in [1.0f64, -1.0] {
        let mut calm = 0.0;
        let mut x = if way > 0.0 { 0.0 } else { total };
        while (0.0..=total).contains(&x) {
            let k = chain.curvature(x);
            if !sharp(k) {
                calm += STEP;
                x += way * STEP;
                continue;
            }
            // Bends in quick succession share one sign.
            if calm > 60.0 {
                let at = x - way * AHEAD;
                if (a..b).contains(&at) {
                    let mut worst = k.abs();
                    let (mut turns, mut last) = (1, k.signum());
                    let mut y = x;
                    while (y - x).abs() < 220.0 && (0.0..=total).contains(&y) {
                        let c = chain.curvature(y);
                        if sharp(c) {
                            worst = worst.max(c.abs());
                            if c.signum() != last {
                                (turns, last) = (turns + 1, c.signum());
                            }
                        }
                        y += way * STEP;
                    }
                    let item = Item::Bend {
                        left: k * way > 0.0,
                        winding: turns > 1,
                        mph: advised(1.0 / worst),
                    };
                    let face = -chain.direction(at) * way;
                    put(s, at, -way as f32, 2.2, item, face);
                }
            }
            calm = 0.0;
            x += way * STEP;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_advise_the_speeds_on_co_119() {
        // CDOT posts 30 mph for bends of about 90 m.
        assert_eq!(advised(92.0), 30);
        assert_eq!(advised(60.0), 20);
    }

    #[test]
    fn short_gaps_in_a_rail_close() {
        let spot = |guard| {
            Some(Spot {
                foot: Vec3::ZERO,
                out: Vec2::X,
                guard,
                clear: false,
            })
        };
        let mut s: Vec<_> = [Guard::Rail; 8]
            .into_iter()
            .chain([Guard::Open; 2])
            .chain([Guard::Rail; 8])
            .map(spot)
            .collect();
        settle(&mut s);
        assert!(s.iter().flatten().all(|s| s.guard == Guard::Rail));
    }
}
