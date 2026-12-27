//! Finds the street that a building or a prop stands on.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{
    Control, EdgeIx, NodeIx, RailEdgeIx, RailGraph, RailKind, RoadClass, RoadGraph,
};
use rtd_world::surface::SurfaceBuilder;
use rustc_hash::FxHashMap as HashMap;

use crate::kit::segment;
use crate::props::signals::{Signalized, signalized};

const CELL: f32 = 64.0;
/// How far streets and tracks beside a tile matter to what stands there.
const MARGIN: f64 = 64.0;

/// Drivable streets, signals, and tracks, by location.
#[derive(Default)]
pub struct Streets {
    cells: HashMap<(i32, i32), Vec<Segment>>,
    junctions: Vec<Signalized>,
    /// Centers of junctions where every approach stops.
    all_way: HashMap<(i32, i32), Vec<Vec2>>,
    /// Junctions by cell.
    corners: HashMap<(i32, i32), Vec<u32>>,
    rails: HashMap<(i32, i32), Vec<Rail>>,
    /// Freeways and ramps where all traffic runs forward, on the ground.
    pub freeways: Vec<EdgeIx>,
    /// Alleys by the tile of their middle.
    alleys: HashMap<TileId, Vec<Alley>>,
}

/// An alley from street to street, toward the east or north, however many
/// pieces the map has.
#[derive(Clone, Debug)]
pub(crate) struct Alley {
    points: Vec<Vec3>,
    /// Half of the width.
    pub half: f32,
}

impl Alley {
    pub fn length(&self) -> f32 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// Point and direction `d` meters from the start.
    pub fn at(&self, mut d: f32) -> Option<(Vec3, Vec2)> {
        for w in self.points.windows(2) {
            let len = w[0].distance(w[1]);
            if d <= len {
                let dir = (w[1] - w[0]).truncate().normalize_or(Vec2::X);
                return Some((w[0].lerp(w[1], d / len.max(0.01)), dir));
            }
            d -= len;
        }
        None
    }

    fn middle(&self) -> Vec2 {
        let middle = self.at(self.length() / 2.0);
        middle.map_or(self.points[0], |m| m.0).truncate()
    }
}

fn alleys(roads: &RoadGraph) -> Vec<Alley> {
    let pieces = roads
        .edges
        .iter()
        .filter(|e| e.class == RoadClass::Alley && e.points.len() > 1 && !e.bridge && !e.tunnel);
    let pieces: Vec<([NodeIx; 2], Alley)> = pieces
        .map(|e| {
            let mut ends = [e.from, e.to];
            let mut points: Vec<Vec3> = e.points.iter().map(|&p| Vec3::from(p)).collect();
            let run = points[points.len() - 1] - points[0];
            if run.x + run.y < 0.0 {
                points.reverse();
                ends.reverse();
            }
            let half = e.width() / 2.0;
            (ends, Alley { points, half })
        })
        .collect();
    let mut starts: HashMap<NodeIx, Vec<usize>> = HashMap::default();
    for (i, (ends, _)) in pieces.iter().enumerate() {
        starts.entry(ends[0]).or_default().push(i);
    }
    let way = |a: Vec3, b: Vec3| (b - a).truncate().normalize_or_zero();
    let mut next = vec![None; pieces.len()];
    let mut first = vec![true; pieces.len()];
    for (i, (ends, a)) in pieces.iter().enumerate() {
        let n = a.points.len();
        let out = way(a.points[n - 2], a.points[n - 1]);
        let ahead = |k: usize| out.dot(way(pieces[k].1.points[0], pieces[k].1.points[1]));
        let on = starts.get(&ends[1]).into_iter().flatten().copied();
        next[i] = on
            .filter(|&k| first[k] && k != i && ahead(k) > 0.9)
            .max_by(|&a, &b| ahead(a).total_cmp(&ahead(b)));
        if let Some(k) = next[i] {
            first[k] = false;
        }
    }
    (0..pieces.len())
        .filter(|&i| first[i])
        .map(|i| {
            let mut out = pieces[i].1.clone();
            let mut on = next[i];
            while let Some(k) = on {
                out.points.extend(&pieces[k].1.points[1..]);
                on = next[k];
            }
            out
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Rail {
    a: Vec3,
    b: Vec3,
    edge: RailEdgeIx,
    kind: RailKind,
    /// Neither in a yard nor in a tunnel.
    open: bool,
}

/// Closest point of a track to a query point.
#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub edge: RailEdgeIx,
    pub kind: RailKind,
    pub point: Vec3,
    pub dir: Vec2,
    pub distance: f32,
}

#[derive(Clone, Copy)]
struct Segment {
    a: Vec2,
    b: Vec2,
    z: [f32; 2],
    edge: EdgeIx,
    half: f32,
    class: RoadClass,
    name: Option<u32>,
}

/// A short, straight piece of a street's centerline.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub a: Vec3,
    pub b: Vec3,
    /// Half the width between the curbs.
    pub half: f32,
    pub class: RoadClass,
}

/// Point on a street's centerline near a query point.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub edge: EdgeIx,
    pub class: RoadClass,
    pub point: Vec2,
    pub z: f32,
    /// Unit direction along the edge's points.
    pub dir: Vec2,
    /// From the query point to the centerline.
    pub distance: f32,
    /// Half the width between the curbs.
    pub half: f32,
}

impl Hit {
    /// From the query point to the curb; negative on the pavement.
    pub fn curb(&self) -> f32 {
        self.distance - self.half
    }
}

fn cell(p: Vec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

impl Streets {
    pub fn new(roads: &RoadGraph, rails: &RailGraph) -> Self {
        let mut out = Self::default();
        for i in 0..roads.edges.len() as u32 {
            out.add_road(roads, EdgeIx(i));
        }
        for i in 0..rails.edges.len() as u32 {
            out.add_rail(rails, RailEdgeIx(i));
        }
        let freeways = (0..roads.edges.len() as u32).map(EdgeIx).filter(|i| {
            let e = &roads.edges[i.ix()];
            let fast = e.class == RoadClass::Motorway || e.link && e.class == RoadClass::Trunk;
            fast && !e.bridge && !e.tunnel && e.lanes.iter().all(|l| l.forward)
        });
        out.freeways = freeways.collect();
        for a in alleys(roads) {
            let tile = TileId::containing(a.middle().as_dvec2());
            out.alleys.entry(tile).or_default().push(a);
        }
        out.junctions = signalized(roads);
        for (i, j) in out.junctions.iter().enumerate() {
            out.corners
                .entry(cell(j.center))
                .or_default()
                .push(i as u32);
        }
        for j in &roads.junctions {
            if j.control == Control::AllWayStop {
                let center = Vec3::from(j.center).truncate();
                out.all_way.entry(cell(center)).or_default().push(center);
            }
        }
        out
    }

    pub(crate) fn alleys(&self, tile: TileId) -> &[Alley] {
        self.alleys.get(&tile).map_or(&[][..], Vec::as_slice)
    }

    /// Only the streets and tracks at the tile at `origin`, without junctions
    /// and alleys.
    pub fn around(b: &SurfaceBuilder, origin: DVec2) -> Self {
        let (lo, hi) = (origin - MARGIN, origin + TILE_SIZE + MARGIN);
        let mut out = Self::default();
        for e in b.edges_within(lo, hi) {
            out.add_road(&b.roads, e);
        }
        for e in b.rails_within(lo, hi) {
            out.add_rail(&b.rails, e);
        }
        out
    }

    fn add_road(&mut self, roads: &RoadGraph, edge: EdgeIx) {
        let e = &roads.edges[edge.ix()];
        if e.class > RoadClass::Busway || e.tunnel || e.bridge {
            return;
        }
        for w in e.points.windows(2) {
            let s = Segment {
                a: Vec2::new(w[0][0], w[0][1]),
                b: Vec2::new(w[1][0], w[1][1]),
                z: [w[0][2], w[1][2]],
                edge,
                half: e.width() / 2.0,
                class: e.class,
                name: e.name,
            };
            let (lo, hi) = (cell(s.a.min(s.b)), cell(s.a.max(s.b)));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    self.cells.entry((x, y)).or_default().push(s);
                }
            }
        }
    }

    fn add_rail(&mut self, rails: &RailGraph, edge: RailEdgeIx) {
        let e = &rails.edges[edge.ix()];
        for w in e.points.windows(2) {
            let (a, b) = (Vec3::from(w[0]), Vec3::from(w[1]));
            let r = Rail {
                a,
                b,
                edge,
                kind: e.kind,
                open: !e.yard && !e.tunnel,
            };
            let (lo, hi) = (cell(a.min(b).truncate()), cell(a.max(b).truncate()));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    self.rails.entry((x, y)).or_default().push(r);
                }
            }
        }
    }

    /// Tracks within `reach`, nearest first, each once.
    pub fn tracks(&self, p: Vec2, reach: f32) -> Vec<Track> {
        let r = Vec2::splat(reach);
        let (lo, hi) = (cell(p - r), cell(p + r));
        let mut out: Vec<Track> = Vec::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for s in self.rails.get(&(x, y)).into_iter().flatten() {
                    let (distance, t) = segment(p, s.a.truncate(), s.b.truncate());
                    if distance >= reach {
                        continue;
                    }
                    let hit = Track {
                        edge: s.edge,
                        kind: s.kind,
                        point: s.a.lerp(s.b, t),
                        dir: (s.b - s.a).truncate().normalize_or(Vec2::X),
                        distance,
                    };
                    match out.iter_mut().find(|o| o.edge == s.edge) {
                        Some(o) if o.distance > distance => *o = hit,
                        Some(_) => {}
                        None => out.push(hit),
                    }
                }
            }
        }
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        out
    }

    /// The closest signalized junction with a center within `reach`.
    pub fn signalized(&self, p: Vec2, reach: f32) -> Option<&Signalized> {
        let r = Vec2::splat(reach);
        let (lo, hi) = (cell(p - r), cell(p + r));
        (lo.0..=hi.0)
            .flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y)))
            .filter_map(|c| self.corners.get(&c))
            .flatten()
            .map(|&i| &self.junctions[i as usize])
            .filter(|j| j.center.distance(p) < reach)
            .min_by(|a, b| a.center.distance(p).total_cmp(&b.center.distance(p)))
    }

    /// Streets where `keep` holds, within 3 m of elevation `z` or of the
    /// `ground`, in pieces up to 1 m long.
    pub fn within(
        &self,
        [lo, hi]: [Vec2; 2],
        z: f32,
        ground: &dyn Fn(Vec2) -> Option<f32>,
        keep: &dyn Fn(Vec2) -> bool,
    ) -> Vec<Piece> {
        let (lo, hi) = (cell(lo), cell(hi));
        let mut out = Vec::new();
        for c in (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))) {
            for s in self.cells.get(&c).into_iter().flatten() {
                let level = |a: f32, b: f32| (a - b).abs() <= 3.0;
                let flat = level(s.z[0], z);
                let n = s.a.distance(s.b).ceil().max(1.0);
                let (a, b) = (s.a.extend(s.z[0]), s.b.extend(s.z[1]));
                for i in 0..n as usize {
                    let (a, b) = (a.lerp(b, i as f32 / n), a.lerp(b, (i + 1) as f32 / n));
                    let p = a.truncate().midpoint(b.truncate());
                    // Long segments lie in several cells.
                    if cell(p) == c
                        && keep(p)
                        && (flat || ground(p).is_some_and(|g| level(a.z.midpoint(b.z), g)))
                    {
                        out.push(Piece {
                            a,
                            b,
                            half: s.half,
                            class: s.class,
                        });
                    }
                }
            }
        }
        out
    }

    /// Light rail tracks outside of yards and tunnels where `keep` holds,
    /// within 5 m of elevation `z`, in pieces up to 1 m long.
    /// Each counts as a street `half` meters wide to each side.
    pub fn trams_within(
        &self,
        [lo, hi]: [Vec2; 2],
        z: f32,
        half: f32,
        keep: &dyn Fn(Vec2) -> bool,
    ) -> Vec<Piece> {
        let (lo, hi) = (cell(lo), cell(hi));
        let mut out = Vec::new();
        for c in (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))) {
            for r in self.rails.get(&c).into_iter().flatten() {
                if r.kind != RailKind::LightRail || !r.open || (r.a.z - z).abs() > 5.0 {
                    continue;
                }
                let n = r.a.distance(r.b).ceil().max(1.0);
                for i in 0..n as usize {
                    let [a, b] = [i, i + 1].map(|i| r.a.lerp(r.b, i as f32 / n));
                    let p = a.truncate().midpoint(b.truncate());
                    if cell(p) == c && keep(p) {
                        out.push(Piece {
                            a,
                            b,
                            half,
                            class: RoadClass::Service,
                        });
                    }
                }
            }
        }
        out
    }

    /// The closest street which cuts the line through `p` along `dir`, and how
    /// far along `dir` the near curb lies; negative behind `p`.
    pub fn crossing(&self, p: Vec2, dir: Vec2, reach: f32) -> Option<(EdgeIx, f32)> {
        let r = Vec2::splat(reach + 8.0);
        let (lo, hi) = (cell(p - r), cell(p + r));
        let mut best: Option<(EdgeIx, f32)> = None;
        for c in (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))) {
            for s in self.cells.get(&c).into_iter().flatten() {
                let d = s.b - s.a;
                let across = dir.perp_dot(d);
                if s.class > RoadClass::Residential || across.abs() < 0.7 * d.length() {
                    continue;
                }
                let u = -dir.perp_dot(s.a - p) / across;
                let t = dir.dot(s.a + d * u - p);
                let curb = (t.abs() - s.half * d.length() / across.abs()).max(0.0);
                if (0.0..=1.0).contains(&u) && curb < reach && best.is_none_or(|b| curb < b.1.abs())
                {
                    best = Some((s.edge, curb.copysign(t)));
                }
            }
        }
        best
    }

    /// The closest street or driveway which a line from `p` along `dir` meets
    /// nearly square, with the distance along the line.
    pub fn across(&self, p: Vec2, dir: Vec2, reach: f32) -> Option<Hit> {
        let end = p + dir * reach;
        let (lo, hi) = (cell(p.min(end)), cell(p.max(end)));
        let mut best: Option<Hit> = None;
        for c in (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))) {
            for s in self.cells.get(&c).into_iter().flatten() {
                let d = s.b - s.a;
                let cut = dir.perp_dot(d);
                if cut.abs() < 0.6 * d.length().max(1e-3) {
                    continue;
                }
                let t = (s.a - p).perp_dot(d) / cut;
                let u = (s.a - p).perp_dot(dir) / cut;
                let first = best.is_none_or(|b| t < b.distance);
                if (0.0..=1.0).contains(&u) && (0.0..=reach).contains(&t) && first {
                    best = Some(Hit {
                        edge: s.edge,
                        class: s.class,
                        point: p + dir * t,
                        z: s.z[0] + (s.z[1] - s.z[0]) * u,
                        dir: d.normalize_or(Vec2::X),
                        distance: t,
                        half: s.half,
                    });
                }
            }
        }
        best
    }

    /// Streets with a piece near the box, in order.
    pub fn edges(&self, [lo, hi]: [Vec2; 2]) -> Vec<EdgeIx> {
        let (lo, hi) = (cell(lo), cell(hi));
        let cells = (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y)));
        let pieces = cells.filter_map(|c| self.cells.get(&c)).flatten();
        let mut out: Vec<EdgeIx> = pieces.map(|s| s.edge).collect();
        out.sort_unstable_by_key(|e| e.0);
        out.dedup();
        out
    }

    /// Whether a stop sign at `p` stands at a junction where every approach
    /// stops.
    pub fn all_way(&self, p: Vec2) -> bool {
        let reach = 22.0;
        let (lo, hi) = (cell(p - reach), cell(p + reach));
        (lo.0..=hi.0)
            .flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y)))
            .filter_map(|c| self.all_way.get(&c))
            .flatten()
            .any(|c| c.distance(p) < reach)
    }

    /// Direction of the nearest street with a matching name.
    pub fn named(&self, p: Vec2, reach: f32, keep: impl Fn(u32) -> bool) -> Option<Vec2> {
        let r = Vec2::splat(reach);
        let (lo, hi) = (cell(p - r), cell(p + r));
        let mut best = (reach, None);
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for s in self.cells.get(&(x, y)).into_iter().flatten() {
                    let d = segment(p, s.a, s.b).0;
                    if d < best.0 && s.name.is_some_and(&keep) {
                        best = (d, Some((s.b - s.a).normalize_or(Vec2::X)));
                    }
                }
            }
        }
        best.1
    }

    /// The street with the nearest curb that passes `keep`, among those whose
    /// center lines lie within `reach` meters.
    pub fn nearest(&self, p: Vec2, reach: f32, keep: impl Fn(RoadClass) -> bool) -> Option<Hit> {
        let r = Vec2::splat(reach);
        let (lo, hi) = (cell(p - r), cell(p + r));
        let mut best: Option<Hit> = None;
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for s in self.cells.get(&(x, y)).into_iter().flatten() {
                    if !keep(s.class) {
                        continue;
                    }
                    let (distance, t) = segment(p, s.a, s.b);
                    if distance < reach && best.is_none_or(|b| distance - s.half < b.curb()) {
                        best = Some(Hit {
                            edge: s.edge,
                            class: s.class,
                            point: s.a.lerp(s.b, t),
                            z: s.z[0] + (s.z[1] - s.z[0]) * t,
                            dir: (s.b - s.a).normalize_or(Vec2::X),
                            distance,
                            half: s.half,
                        });
                    }
                }
            }
        }
        best
    }

    /// Whether `p` lies between the two directions of a street of `class`, no
    /// more than `reach` meters from the pavement of either.
    pub fn in_median(&self, p: Vec2, reach: f32, class: RoadClass) -> bool {
        let r = Vec2::splat(30.0);
        let (lo, hi) = (cell(p - r), cell(p + r));
        let mut left: Vec<Vec2> = Vec::new();
        for (x, y) in (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))) {
            for s in self.cells.get(&(x, y)).into_iter().flatten() {
                let (distance, t) = segment(p, s.a, s.b);
                let dir = (s.b - s.a).normalize_or_zero();
                let on_left = dir.perp_dot(p - s.a.lerp(s.b, t)) > 0.0;
                if s.class == class && on_left && distance - s.half < reach {
                    left.push(dir);
                }
            }
        }
        left.iter().any(|a| left.iter().any(|b| a.dot(*b) < -0.9))
    }

    /// The nearest street with traffic and an address, not an alley or a
    /// driveway.
    pub fn front(&self, p: Vec2, reach: f32) -> Option<Hit> {
        self.nearest(p, reach, |c| {
            c <= RoadClass::Residential || c == RoadClass::Busway
        })
    }

    /// Distance to any pavement's edge; negative on the pavement.
    pub fn clearance(&self, p: Vec2) -> f32 {
        // Further than from the middle of the widest street to its curb.
        const REACH: f32 = 30.0;
        self.nearest(p, REACH, |_| true).map_or(REACH, |h| h.curb())
    }
}

#[cfg(test)]
mod tests {
    use rtd_core::world::{Lane, LaneKind, RoadEdge, Surface};

    use super::*;

    fn piece(from: u32, to: u32, points: [[f32; 2]; 2]) -> RoadEdge {
        let lane = Lane {
            kind: LaneKind::Drive,
            forward: true,
            width: 4.0,
            turns: 0,
        };
        RoadEdge {
            from: NodeIx(from),
            to: NodeIx(to),
            points: points.map(|[x, y]| [x, y, 0.0]).to_vec(),
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Alley,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 5.0,
            lanes: vec![lane],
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
    fn alleys_join_straight_ahead() {
        let roads = RoadGraph {
            edges: vec![
                piece(1, 2, [[0.0, 30.0], [0.0, 80.0]]),
                piece(1, 0, [[0.0, 30.0], [0.0, 0.0]]),
                piece(1, 3, [[0.0, 30.0], [40.0, 30.0]]),
            ],
            ..Default::default()
        };
        let mut lengths: Vec<f32> = alleys(&roads).iter().map(Alley::length).collect();
        lengths.sort_by(f32::total_cmp);
        assert_eq!(lengths, [40.0, 80.0]);
    }
}
