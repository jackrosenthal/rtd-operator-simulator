//! Wear and crosswalks on the pavement of bus stations: slabs, tire darkening,
//! and oil where engines idle.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

use glam::{DVec2, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{
    AreaKind, EdgeIx, LaneKind, NodeIx, PropKind, RoadClass, RoadEdge, RoadGraph, Surface, Tile,
};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::ribbon::{drivable, xy};
use rtd_world::surface::{Ground, SurfaceBuilder, Triangle};

use crate::drape::{Corner, Drape};
use crate::kit::{contains, ring};
use crate::markings::Painter;
use crate::noise::{Dice, hash, unit, value};
use crate::paint::GroundMaterials;
use crate::stations::boulder;

const LIFT: f32 = 0.0015;
/// Slabs are 15 feet square.
const SLAB: f64 = 4.57;
const DARK: [f32; 3] = [0.06, 0.055, 0.05];
/// Stations where aerial photos show crosswalks which the map leaves out.
const PAINTED: [DVec2; 1] = [DVec2::new(15585.0, -4920.0)];

struct Yard {
    outer: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
    /// Corner and direction of the slabs, in world coordinates.
    corner: DVec2,
    along: DVec2,
}

impl Yard {
    fn holds(&self, p: DVec2) -> bool {
        let p = p.as_vec2();
        contains(&self.outer, p) && !self.holes.iter().any(|h| contains(h, p))
    }
}

pub struct Yards {
    yards: Vec<Yard>,
    origin: DVec2,
}

fn driven(c: RoadClass) -> bool {
    drivable(c) && c != RoadClass::ParkingAisle
}

/// Busways connected to `seed`.  Tiles which share a station agree on these.
fn connected(g: &RoadGraph, seed: EdgeIx) -> BTreeSet<EdgeIx> {
    let mut found = BTreeSet::from([seed]);
    let mut open = vec![seed];
    while let Some(e) = open.pop() {
        let e = &g.edges[e.ix()];
        for n in [e.from, e.to] {
            for &next in &g.nodes[n.ix()].edges {
                if g.edges[next.ix()].class == RoadClass::Busway && found.insert(next) {
                    open.push(next);
                }
            }
        }
    }
    found
}

/// Main direction of the edges, where opposite and square directions agree.
fn direction<'a>(edges: impl Iterator<Item = &'a RoadEdge>) -> DVec2 {
    let mut sum = DVec2::ZERO;
    for w in edges.flat_map(|e| e.points.windows(2)) {
        let d = xy(w[1]) - xy(w[0]);
        sum += DVec2::from_angle(4.0 * d.to_angle()) * d.length();
    }
    DVec2::from_angle(sum.to_angle() / 4.0)
}

impl Yards {
    pub fn new(tile: &Tile, b: &SurfaceBuilder, edges: &[EdgeIx]) -> Self {
        let g = &*b.roads;
        let origin = tile.id.origin();
        let local = |r: &[[f32; 2]]| -> Vec<Vec2> {
            let r = ring(r).into_iter();
            r.map(|p| (p.as_dvec2() - origin).as_vec2()).collect()
        };
        let areas = tile.areas.iter().filter(|a| a.kind == AreaKind::Roadway);
        let yards = areas.map(|a| {
            let mut yard = Yard {
                outer: local(&a.shape.outer),
                holes: a.shape.holes.iter().map(|h| local(h)).collect(),
                corner: DVec2::ZERO,
                along: DVec2::X,
            };
            let held = |e: &&EdgeIx| {
                let e = &g.edges[e.ix()];
                driven(e.class) && e.points.iter().any(|&q| yard.holds(xy(q) - origin))
            };
            let inside: Vec<EdgeIx> = edges.iter().filter(held).copied().collect();
            let busway = |e: &&EdgeIx| g.edges[e.ix()].class == RoadClass::Busway;
            let whole = match inside.iter().filter(busway).min() {
                Some(&seed) => connected(g, seed),
                None => inside.into_iter().collect(),
            };
            if let Some(first) = whole.first() {
                yard.corner = xy(g.edges[first.ix()].points[0]);
                yard.along = direction(whole.iter().map(|e| &g.edges[e.ix()]));
            }
            yard
        });
        Self {
            yards: yards.collect(),
            origin,
        }
    }

    fn at(&self, p: DVec2) -> Option<&Yard> {
        self.yards.iter().find(|y| y.holds(p))
    }

    /// Whether the spot, in tile coordinates, has slabs from here.
    pub fn poured(&self, drape: &Drape, p: DVec2) -> bool {
        self.within(p) && poured(drape, p)
    }

    /// Adds wear on one sheet, before the markings.
    pub fn wear(
        &self,
        out: &mut MeshData,
        b: &SurfaceBuilder,
        tile: &Tile,
        drape: &Drape,
        edges: &[EdgeIx],
        m: &GroundMaterials,
    ) {
        let mut brush = Brush { out, drape };
        for y in &self.yards {
            self.slabs(&mut brush, y, m);
        }
        let mut lanes = Vec::new();
        for &ix in edges {
            let e = &b.roads.edges[ix.ix()];
            if !driven(e.class) || !e.points.iter().any(|&q| self.within(xy(q) - self.origin)) {
                continue;
            }
            let drift = b.drift(ix);
            for (i, l) in e.lanes.iter().enumerate() {
                if !matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express) {
                    continue;
                }
                let mut line = Vec::new();
                let mut s = 0.0;
                for (k, &q) in e.points.iter().enumerate() {
                    let q = xy(q) - self.origin;
                    let near = [k.max(1) - 1, (k + 1).min(e.points.len() - 1)];
                    let d = xy(e.points[near[1]]) - xy(e.points[near[0]]);
                    let o = e.lane_offset(i) as f64 + drift.lane(i, s);
                    line.push(q - d.normalize_or(DVec2::X).perp() * o);
                    if let Some(&n) = e.points.get(k + 1) {
                        s += (xy(n) - self.origin).distance(q);
                    }
                }
                if !l.forward {
                    line.reverse();
                }
                lanes.push(line);
            }
        }
        for line in &lanes {
            brush.tires(line, self.origin, m, |p| self.within(p));
        }
        for p in &tile.props {
            if matches!(p.kind, PropKind::BusStopSign { .. }) {
                let at = DVec2::new(p.pos[0].into(), p.pos[1].into()) - self.origin;
                self.drips(&mut brush, at, &lanes, m);
            }
        }
    }

    fn slabs(&self, brush: &mut Brush, y: &Yard, m: &GroundMaterials) {
        let (u, v) = (y.along * SLAB, y.along.perp() * SLAB);
        let grid = |p: Vec2| {
            let d = p.as_dvec2() + self.origin - y.corner;
            DVec2::new(d.dot(u), d.dot(v)) / (SLAB * SLAB)
        };
        let lo = y.outer.iter().fold(DVec2::MAX, |a, &p| a.min(grid(p)));
        let hi = y.outer.iter().fold(DVec2::MIN, |a, &p| a.max(grid(p)));
        let (lo, hi) = (lo.floor().as_i64vec2(), hi.ceil().as_i64vec2());
        let at = |i: f64, j: f64| y.corner - self.origin + u * i + v * j;
        let used = |i: i64, j: i64| {
            [0.02, 0.35, 0.65, 0.98].iter().any(|a| {
                [0.02, 0.35, 0.65, 0.98].iter().any(|b| {
                    let p = at(i as f64 + a, j as f64 + b);
                    y.holds(p) && poured(brush.drape, p)
                })
            })
        };
        let cells: BTreeSet<(i64, i64)> = (lo.x..hi.x)
            .flat_map(|i| (lo.y..hi.y).map(move |j| (i, j)))
            .filter(|&(i, j)| used(i, j))
            .collect();
        let salt = hash(y.corner.x as i64, y.corner.y as i64, 61);
        for &(i, j) in &cells {
            let (x, z) = (i as f64, j as f64);
            let [a, b, c, d] = [
                at(x, z),
                at(x + 1.0, z),
                at(x + 1.0, z + 1.0),
                at(x, z + 1.0),
            ];
            // Pours differ a little, and a few slabs were replaced since.
            let (kind, tone) = (unit(i, j, salt), unit(i, j, salt + 1));
            if kind < 0.03 {
                let k = 0.70 + 0.16 * tone;
                brush.polygon(m.pad, &[a, b, c, d], [k * 0.93, k * 0.97, k, 1.0]);
            } else if kind < 0.4 {
                let [r, g, b_] = DARK;
                brush.polygon(m.stain, &[a, b, c, d], [r, g, b_, 0.02 + 0.06 * tone]);
            }
            for (p, q, other) in [
                (a, b, None),
                (a, d, None),
                (b, c, Some((i + 1, j))),
                (d, c, Some((i, j + 1))),
            ] {
                let measured = boulder::jointed((p + q) / 2.0 + self.origin);
                if !measured && other.is_none_or(|o| !cells.contains(&o)) {
                    let n = (q - p).normalize().perp();
                    let line = |half: f64| [p - n * half, q - n * half, q + n * half, p + n * half];
                    brush.polygon(m.sealant, &line(0.014), [1.0, 1.0, 1.0, 0.75]);
                }
            }
        }
    }

    /// Oil under the engines of buses at the gate whose sign is at `sign`.
    fn drips(&self, brush: &mut Brush, sign: DVec2, lanes: &[Vec<DVec2>], m: &GroundMaterials) {
        /// From the front of a bus to the middle of the engine.
        const ENGINE: f64 = 10.6;
        let mut best = (9.0, DVec2::ZERO, DVec2::X);
        for w in lanes.iter().flat_map(|l| l.windows(2)) {
            let d = w[1] - w[0];
            let t = ((sign - w[0]).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let q = w[0] + d * t;
            if q.distance(sign) < best.0 {
                best = (q.distance(sign), q, d.normalize_or(DVec2::X));
            }
        }
        let (far, lane, d) = best;
        if far >= 9.0 {
            return;
        }
        let toward = (lane - sign).normalize_or(d.perp());
        let steps = (0..40).map(|k| sign + toward * (k as f64 * 0.2));
        let Some(curb) = steps.into_iter().find(|&p| poured(brush.drape, p)) else {
            return;
        };
        let world = (self.origin + sign).round().as_i64vec2();
        let mut dice = Dice::new(hash(world.x, world.y, 63));
        let engine = curb + toward * 1.7 - d * ENGINE;
        brush.oil(engine, d, &mut dice, m);
    }

    /// Paints crosswalks where walkways cross the pavement between islands.
    /// `taken` has the centers of crosswalks from the map.
    pub fn crosswalks(
        &self,
        painter: &mut Painter,
        g: &RoadGraph,
        edges: &[EdgeIx],
        taken: &[DVec2],
        m: &GroundMaterials,
    ) {
        let middle = self.origin + TILE_SIZE / 2.0;
        if self.yards.is_empty() || !PAINTED.iter().any(|p| p.distance(middle) < 500.0) {
            return;
        }
        for (a, b) in self.crossings(g, edges) {
            let (mid, len) = ((a + b) / 2.0, a.distance(b));
            let Some(yard) = self.at(mid) else { continue };
            let d = (b - a) / len;
            // Bars point along the traffic, also where people cross at a slant.
            let square = yard.along.perp();
            let axis = match yard.along.dot(d).abs() < square.dot(d).abs() {
                true => yard.along,
                false => square,
            };
            // Sidewalks along the street cross the mouth without paint.
            let mouth = [-7.0, 7.0].iter().any(|&o| {
                let p = mid + axis * o;
                let ground = painter.drape.ground(p.as_vec2());
                !self.within(p) && ground.is_some_and(|g| matches!(g.1, Ground::Road(_)))
            });
            if mouth || taken.iter().any(|t| t.distance(mid) < 5.0) {
                continue;
            }
            const PITCH: f64 = 1.2;
            let n = ((len - 0.5) / PITCH).floor() as i32;
            for k in 0..n {
                let c = mid + d * (PITCH * (k as f64 - (n - 1) as f64 / 2.0));
                let (h, w) = (axis * 1.1, d * 0.3);
                let bar = [c - h - w, c + h - w, c + h + w, c - h + w];
                painter.polygon(m.white, &bar, 0.003);
            }
        }
    }

    fn within(&self, p: DVec2) -> bool {
        self.at(p).is_some()
    }

    /// Ends of the walkways' stretches on the pavement, curb to curb.
    fn crossings(&self, g: &RoadGraph, edges: &[EdgeIx]) -> Vec<(DVec2, DVec2)> {
        const STEP: f64 = 0.25;
        // Stretches, with the node where one continues past the walkway's end.
        type End = (DVec2, Option<NodeIx>);
        let mut runs: Vec<[End; 2]> = Vec::new();
        for &ix in edges {
            let e = &g.edges[ix.ix()];
            if !matches!(e.class, RoadClass::Footway | RoadClass::Pedestrian) || e.layer != 0 {
                continue;
            }
            let mut line = Vec::new();
            for w in e.points.windows(2) {
                let [a, b] = [w[0], w[1]].map(|q| xy(q) - self.origin);
                let n = (a.distance(b) / STEP).ceil().max(1.0) as usize;
                line.extend((0..n).map(|k| a.lerp(b, k as f64 / n as f64)));
            }
            line.extend(e.points.last().map(|&q| xy(q) - self.origin));
            let mut start: Option<End> = None;
            for (k, &p) in line.iter().enumerate() {
                match (self.within(p), start) {
                    (true, None) => start = Some((p, (k == 0).then_some(e.from))),
                    (false, Some(s)) => {
                        runs.push([s, (p, None)]);
                        start = None;
                    }
                    _ => {}
                }
            }
            if let (Some(s), Some(&p)) = (start, line.last()) {
                runs.push([s, (p, Some(e.to))]);
            }
        }
        // Lanes cut walkways in pieces.
        let mut at: HashMap<NodeIx, Vec<usize>> = HashMap::new();
        for (i, r) in runs.iter().enumerate() {
            for n in r.iter().filter_map(|e| e.1) {
                at.entry(n).or_default().push(i);
            }
        }
        let mut done = vec![false; runs.len()];
        let mut out = Vec::new();
        for i in 0..runs.len() {
            if std::mem::replace(&mut done[i], true) {
                continue;
            }
            let mut ends = runs[i];
            for side in [0, 1] {
                while let Some(n) = ends[side].1 {
                    let ahead = (ends[side].0 - ends[1 - side].0).normalize_or_zero();
                    let next = at[&n].iter().filter(|&&k| !done[k]).find_map(|&k| {
                        let far = runs[k][usize::from(runs[k][0].1 == Some(n))];
                        let on = (far.0 - ends[side].0).normalize_or_zero();
                        (on.dot(ahead) > 0.8).then_some((k, far))
                    });
                    let Some((k, far)) = next else { break };
                    done[k] = true;
                    ends[side] = far;
                }
            }
            let [a, b] = ends.map(|e| e.0);
            if (7.0..32.0).contains(&a.distance(b)) {
                out.push((a, b));
            }
        }
        out
    }
}

pub(crate) struct Brush<'a> {
    pub out: &'a mut MeshData,
    pub drape: &'a Drape<'a>,
}

fn concrete(t: &Triangle) -> bool {
    matches!(t.ground, Ground::Road(Surface::Concrete) | Ground::BusPad)
}

fn poured(drape: &Drape, p: DVec2) -> bool {
    drape
        .triangle(p.as_vec2())
        .is_some_and(|(_, t)| concrete(t))
}

impl Brush<'_> {
    /// Film of rubber and oil along a lane, darker where tires scrub in turns.
    /// `origin` is that of the tile.
    pub(crate) fn tires(
        &mut self,
        line: &[DVec2],
        origin: DVec2,
        m: &GroundMaterials,
        within: impl Fn(DVec2) -> bool,
    ) {
        let mut points: Vec<DVec2> = Vec::new();
        for w in line.windows(2) {
            let n = (w[0].distance(w[1]) / 5.0).ceil().max(1.0);
            points.extend((0..n as usize).map(|k| w[0].lerp(w[1], k as f64 / n)));
        }
        points.extend(line.last());
        let n = points.len();
        let rows: Vec<(DVec2, DVec2, f32)> = (0..n)
            .map(|k| {
                let (a, b) = (points[k.max(1) - 1], points[(k + 1).min(n - 1)]);
                let d = (b - a).normalize_or(DVec2::X);
                let turn = (points[k] - a).angle_to(b - points[k]).abs();
                let turn = if turn.is_finite() { turn } else { 0.0 };
                let bend = turn / (a.distance(b) / 2.0).max(1.0);
                let world = origin + points[k];
                let patchy = 0.55 + 0.9 * value(world, 13.0, 62);
                let dark = 0.27 + 0.15 * (bend / 0.07).min(1.0) as f32;
                (points[k], d.perp(), dark * patchy)
            })
            .collect();
        for w in rows.windows(2) {
            if !within(w[0].0) && !within(w[1].0) {
                continue;
            }
            for (o, k) in [
                ([-2.1, -1.2], [0.0, 1.0]),
                ([-1.2, 0.0], [1.0, 0.75]),
                ([0.0, 1.2], [0.75, 1.0]),
                ([1.2, 2.1], [1.0, 0.0]),
            ] {
                let c = |r: &(DVec2, DVec2, f32), i: usize| (r.0 + r.1 * o[i], r.2 * k[i]);
                self.film(
                    m.stain,
                    &[c(&w[0], 0), c(&w[1], 0), c(&w[1], 1), c(&w[0], 1)],
                );
            }
        }
    }

    /// Oil which dripped from an engine at `engine`, on a bus which faces `d`.
    pub(crate) fn oil(&mut self, engine: DVec2, d: DVec2, dice: &mut Dice, m: &GroundMaterials) {
        let mut blob = |along: f64, across: f64, size: [f64; 2], dark: f32, dice: &mut Dice| {
            const N: usize = 9;
            let c = engine + d * along + d.perp() * across;
            let rim: Vec<DVec2> = (0..N)
                .map(|k| {
                    let a = DVec2::from_angle(k as f64 / N as f64 * TAU);
                    let r = dice.range(0.7, 1.25) as f64;
                    c + (d * a.x * size[0] + d.perp() * a.y * size[1]) * r
                })
                .collect();
            for k in 0..N {
                self.film(
                    m.stain,
                    &[(c, dark), (rim[k], 0.0), (rim[(k + 1) % N], 0.0)],
                );
            }
        };
        for _ in 0..3 {
            let (x, y) = (dice.range(-1.6, 1.2) as f64, dice.range(-0.35, 0.35) as f64);
            let size = [dice.range(0.8, 1.9) as f64, dice.range(0.35, 0.7) as f64];
            let dark = dice.range(0.35, 0.7);
            blob(x, y, size, dark, dice);
        }
        for _ in 0..5 {
            let (x, y) = (dice.range(-3.0, 6.0) as f64, dice.range(-0.9, 0.9) as f64);
            let r = dice.range(0.08, 0.26) as f64;
            let dark = dice.range(0.4, 0.75);
            blob(x, y, [r * 1.3, r], dark, dice);
        }
    }

    fn corners(&mut self, m: MaterialId, c: &mut [Corner]) {
        let area: f32 = (0..c.len())
            .map(|i| c[i].p.perp_dot(c[(i + 1) % c.len()].p))
            .sum();
        if area < 0.0 {
            c.reverse();
        }
        self.drape.polygon(self.out, m, c, LIFT, concrete);
    }

    /// Convex, in tile coordinates.
    pub(crate) fn polygon(&mut self, m: MaterialId, p: &[DVec2], color: [f32; 4]) {
        let q = p.iter().map(|p| p.as_vec2());
        let mut c: Vec<Corner> = q.map(|p| Corner::new(p, p, color)).collect();
        self.corners(m, &mut c);
    }

    /// Dark film as dense as each corner says.
    fn film(&mut self, m: MaterialId, p: &[(DVec2, f32)]) {
        let [r, g, b] = DARK;
        let corner = |&(p, a): &(DVec2, f32)| {
            let p = p.as_vec2();
            Corner::new(p, p, [r, g, b, a])
        };
        let mut c: Vec<Corner> = p.iter().map(corner).collect();
        self.corners(m, &mut c);
    }
}
