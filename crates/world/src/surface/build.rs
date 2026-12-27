//! Turns the roads, tracks, and land around a tile into sheets.

use std::collections::{HashMap, HashSet};

use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_core::curbs::Curb;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::underpasses::Cover;
use rtd_core::world::*;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use super::arrange::Arrangement;
use super::creek::{Creek, creeks};
use super::crosswalk::{CROSSWALK_WIDTH, Crosswalk, Stripes};
use super::cut::{self, Cut};
use super::field::{
    Apron, BALLAST, BALLAST_HALF, CURB_BACK, FACE, Field, PANEL_END, Sample, Span, TRACKWAY, Track,
    elevation, wedge,
};
use super::halls::BOULDER_JUNCTION;
use super::junction::{Arm, Corner, RAMP_FLARE, RAMP_HALF, RAMP_LENGTH, Ramp};
use super::plan::{Contour, Lookup, Region, area, shape, unsnap};
use super::platform;
use super::relief::{self, Nearness, Relief};
use super::ribbon::{Cap, Drift, Ribbon, continuation, drivable, minor, street, xy};
use super::{Ground, Level, Sheet, SurfaceBuilder, Triangle};

/// Width of the gutter between a street and the curb.
pub const GUTTER: f64 = 0.45;
/// Largest hole, in square meters, which a bus's turn may leave.
const SLIVER: f64 = 25.0;
/// Largest gap between lanes, in square meters, and its width in meters, which
/// is pavement instead of an island.
const ISLAND: f64 = 60.0;
const THIN: f64 = 0.8;
const WALK: f64 = 1.7;
/// Beyond the deck's pavement or walk, for the parapet to stand on.
const PARAPET: f64 = 0.45;
/// Meters around the end of a ramp within which a deck has no notches.
const FORK: f64 = 22.0;
/// Half the greatest gap that a deck closes there.
const GORE: f64 = 7.0;
/// Widest strip between two freeway roads which is paved, with a barrier or a
/// painted buffer.  DRCOG's outlines show dirt in most wider ones.
const STRIP: f64 = 2.6;
const CHAMFER: f64 = 13.0;
const SLAB_HALF: f64 = 1.45;
const PANEL_HALF: f64 = 1.7;
const GRAVEL: f64 = 0.95;
/// Floor to the outside of a tunnel's ceiling.
const CEILING: f64 = 6.6;
/// The same where a street or a park on a lid leaves less room.
const LOW_CEILING: f64 = 4.9;
/// Meters by which the coarse sheet may miss the height of open land.  Misses
/// add up between neighbors.
const SLACK: f64 = 0.15;
/// Meters by which a sheet may miss a survey beside a street, and what each
/// meter away from the street adds.
const ROUGHNESS: (f64, f64) = (0.3, 0.022);
/// The same for the coarse sheet, and far from every street.
const FAR_ROUGHNESS: (f64, f64, f64) = (1.3, 0.014, 5.0);
/// Longest side of a triangle along a road, so that grades stay smooth.
const STEP: f64 = 8.0;
pub(super) const MARGIN: f64 = 70.0;
const DOWNTOWN: f64 = 9000.0;

/// Everything near the tile that one sheet needs.
struct Inputs<'a> {
    builder: &'a SurfaceBuilder,
    tile: &'a Tile,
    relief: Option<&'a Relief>,
    origin: DVec2,
    part: u32,
    level: Level,
    /// Edges to draw, and neighbors that only shape the height.
    edges: Vec<(EdgeIx, bool)>,
    paths: Vec<EdgeIx>,
    rails: Vec<(RailEdgeIx, bool)>,
}

/// [`SurfaceBuilder::gaps`]
pub fn gaps(b: &SurfaceBuilder, id: TileId, most: f64) -> Vec<Vec<DVec2>> {
    let origin = id.origin();
    let (lo, hi) = (origin - MARGIN, origin + TILE_SIZE + MARGIN);
    let ground = b.road_index.within(lo, hi).into_iter();
    let ground = ground.filter(|e| b.road_group[*e as usize] == 0);
    let (edges, paths): (Vec<u32>, Vec<u32>) =
        ground.partition(|e| drivable(b.roads.edges[*e as usize].class));
    let rails = b.rail_index.within(lo, hi).into_iter();
    let tile = Tile {
        id,
        terrain: vec![0.0; (TERRAIN_CELLS + 1).pow(2)],
        holes: vec![],
        roads: vec![],
        rails: vec![],
        buildings: vec![],
        areas: vec![],
        lines: vec![],
        props: vec![],
        cover: vec![],
    };
    let inputs = Inputs {
        builder: b,
        tile: &tile,
        relief: None,
        origin,
        part: 0,
        level: Level::Base,
        edges: edges.into_iter().map(|e| (EdgeIx(e), true)).collect(),
        paths: paths.into_iter().map(EdgeIx).collect(),
        rails: rails
            .filter(|r| b.rail_group[*r as usize] == 0)
            .map(|r| (RailEdgeIx(r), true))
            .collect(),
    };
    let layout = inputs.layout();
    // Raised medians between two halves of a street, by the trace.
    let curbs: Vec<Vec<DVec2>> = layout
        .ribbons
        .iter()
        .filter_map(|r| {
            let e = &b.roads.edges[r.edge as usize];
            let t = e.traced.as_ref()?;
            let median = t.paint[0] == Paint::Curb && r.one_way && e.lanes[0].forward;
            let (from, to) = t.shown(r.len());
            let inside = r.s.iter().copied().filter(|s| (from..to).contains(s));
            let all = std::iter::once(from).chain(inside).chain([to]);
            let at = |s: f64| {
                let (p, n) = r.at(s);
                p - n * t.border(0, s)
            };
            (median && from < to).then(|| all.map(at).collect())
        })
        .collect();
    let traced = |c: &Contour| {
        c.iter()
            .any(|&p| curbs.iter().any(|l| distance(l, unsnap(p)) < 0.6))
    };
    let gaps = layout.pavement.contours.iter().filter(|c| {
        // A neighbor sees the same gap.
        let low = c.iter().map(|&p| unsnap(p)).reduce(DVec2::min);
        let here = |p: DVec2| p.cmpge(DVec2::ZERO).all() && p.cmplt(DVec2::splat(TILE_SIZE)).all();
        (-most..0.0).contains(&area(c)) && low.is_some_and(here) && !traced(c)
    });
    gaps.map(|c| c.iter().rev().map(|&p| unsnap(p) + origin).collect())
        .collect()
}

/// Sheets in full detail, and without curbs, gutters, and ramps.
/// `relief` holds finer heights than the tile, where there are any.
pub fn sheets(
    b: &SurfaceBuilder,
    tile: &Tile,
    relief: Option<&Relief>,
) -> (Vec<Sheet>, Vec<Sheet>) {
    let origin = tile.id.origin();
    let (lo, hi) = (origin - MARGIN, origin + TILE_SIZE + MARGIN);
    let (roads, rails) = (b.road_index.within(lo, hi), b.rail_index.within(lo, hi));
    let g = &*b.roads;
    let make = |level: Level, group: u32| {
        let own = |e: &u32| b.road_group[*e as usize] == group;
        let mut edges = Vec::new();
        let mut paths = Vec::new();
        for e in roads.iter().filter(|e| own(e)) {
            if drivable(g.edges[*e as usize].class) {
                edges.push((EdgeIx(*e), true));
            } else {
                paths.push(EdgeIx(*e));
            }
        }
        if level != Level::Base {
            let mut near = HashSet::new();
            for &(e, _) in &edges {
                let e = &g.edges[e.ix()];
                for n in [e.from, e.to] {
                    near.extend(
                        g.nodes[n.ix()]
                            .edges
                            .iter()
                            .copied()
                            .filter(|x| !own(&x.0) && drivable(g.edges[x.ix()].class)),
                    );
                }
            }
            let mut near: Vec<EdgeIx> = near.into_iter().collect();
            near.sort();
            edges.extend(near.into_iter().map(|e| (e, false)));
            edges.sort();
        }
        let rails = rails
            .iter()
            .filter(|r| b.rail_group[**r as usize] == group)
            .map(|r| (RailEdgeIx(*r), true))
            .collect();
        Inputs {
            builder: b,
            tile,
            relief,
            origin,
            part: group,
            level,
            edges,
            paths,
            rails,
        }
    };
    let mut groups: Vec<u32> = roads
        .iter()
        .map(|&e| b.road_group[e as usize])
        .chain(rails.iter().map(|&r| b.rail_group[r as usize]))
        .collect();
    groups.push(0);
    groups.sort();
    groups.dedup();
    let mut out = (Vec::new(), Vec::new());
    for part in groups {
        let inputs = make(b.group_level[part as usize], part);
        let layout = inputs.layout();
        let full = inputs.build(&layout, true);
        if full.triangles.is_empty() && part > 0 {
            continue;
        }
        out.0.push(full);
        out.1.push(inputs.build(&layout, false));
    }
    out
}

/// Outlines of everything on one sheet, before curbs.
#[derive(Default)]
struct Layout {
    ribbons: Vec<Ribbon>,
    /// Indices of the ribbons to draw.
    drawn: Vec<usize>,
    tracks: Vec<Track>,
    pavement: Region,
    /// Part of the pavement: loops and turns of buses.
    apron: Region,
    /// Raised platforms beside bus lanes, with the gutters around.
    platforms: Region,
    /// Pavement other than asphalt.
    surfaces: Vec<(Surface, Region)>,
    drive: Region,
    walk: Region,
    cycle: Region,
    trail: Region,
    slab: Region,
    /// Paving where streets and paths cross ballasted track.
    panel: Region,
    ballast: Region,
    /// Gravel beside roads without curbs.
    gravel: Region,
    deck: Option<Region>,
    areas: Vec<(Region, AreaKind, Option<f32>)>,
    ramps: Vec<Ramp>,
    creeks: Vec<Creek>,
    curbs: Vec<Curb>,
    /// Openings in the ground where tunnels enter a hill.
    bores: Region,
    cut: Option<Cut>,
}

/// Smallest contour in square meters, and the greatest error in meters.
const FINE: (f64, f64) = (0.5, 0.012);
const ROUGH: (f64, f64) = (2.0, 0.2);
/// Meters of the roads at the ends of a deck which shape the deck's height.
const APPROACH: f64 = 40.0;
/// Shapes this far outside the tile still affect the inside.
const CLIP: f64 = 24.0;

type Mesh = ConstrainedDelaunayTriangulation<Point2<f64>>;

struct Labels {
    full: bool,
    surfaces: Vec<(Surface, Lookup)>,
    street: Lookup,
    pan: Lookup,
    platforms: Lookup,
    face: Lookup,
    back: Lookup,
    ballast: Lookup,
    gravel: Lookup,
    slab: Lookup,
    panel: Lookup,
    drive: Lookup,
    walk: Lookup,
    cycle: Lookup,
    trail: Lookup,
    deck: Option<Lookup>,
    bores: Lookup,
    /// The bottom of cuts to tunnels, the same with the upright sides, and the
    /// paved part.
    cut: [Lookup; 3],
    covers: Vec<(Cover, Lookup)>,
    areas: Vec<(DVec2, DVec2, Lookup, AreaKind, Option<f32>)>,
}

fn poly(p: &Polygon, origin: DVec2) -> Region {
    let ring = |r: &Vec<[f32; 2]>| -> Contour {
        shape(
            r.iter()
                .map(|q| DVec2::new(q[0] as f64, q[1] as f64) - origin),
        )
    };
    let mut contours = vec![ring(&p.outer)];
    contours.extend(p.holes.iter().map(|h| {
        let mut c = ring(h);
        c.reverse();
        c
    }));
    Region { contours }
}

/// Stretches of a track that `crossed` covers, in meters along the track, with
/// room for a skewed crossing's corners.
fn crossed_stretches(p: &[DVec2], crossed: impl Fn(DVec2) -> bool) -> Vec<(f64, f64)> {
    const STEP: f64 = 0.4;
    const ROOM: f64 = 2.2;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut start = 0.0;
    for w in p.windows(2) {
        let len = w[0].distance(w[1]);
        let n = (len / STEP).ceil().max(1.0);
        for i in 0..n as usize {
            let t = i as f64 / n;
            if crossed(w[0].lerp(w[1], t)) {
                let s = start + len * t;
                match out.last_mut() {
                    Some(l) if s - ROOM < l.1 + 1.5 => l.1 = s + ROOM,
                    _ => out.push((s - ROOM, s + ROOM)),
                }
            }
        }
        start += len;
    }
    out.iter()
        .map(|&(a, b)| (a.max(0.0), b.min(start)))
        .collect()
}

fn distance(line: &[DVec2], p: DVec2) -> f64 {
    line.windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            let t = (p - w[0]).dot(d) / d.length_squared().max(1e-9);
            p.distance(w[0] + d * t.clamp(0.0, 1.0))
        })
        .fold(f64::MAX, f64::min)
}

/// Meters from `p` along `way` to a line which runs against the traffic, where
/// `way` points to the left of the traffic.
fn oncoming(line: &[DVec2], p: DVec2, way: DVec2) -> Option<f64> {
    line.windows(2)
        .filter_map(|w| {
            let d = w[1] - w[0];
            let turn = way.perp_dot(d);
            let against = d.dot(way.perp()) > 0.0;
            let t = (w[0] - p).perp_dot(way) / turn;
            let far = (w[0] - p).perp_dot(d) / turn;
            (against && (-0.01..=1.01).contains(&t) && far > 0.0).then_some(far)
        })
        .min_by(f64::total_cmp)
}

/// Pavement between the halves of a traced street, where the rows and the
/// median have ended before an intersection.
fn past_medians(g: &RoadGraph, drawn: &[&Ribbon]) -> Vec<Contour> {
    const WIDE: f64 = 20.0;
    const LONG: f64 = 80.0;
    const LAP: f64 = 0.1;
    let halves: Vec<(&Ribbon, &Traced)> = drawn
        .iter()
        .filter_map(|&r| {
            let e = &g.edges[r.edge as usize];
            let t = e.traced.as_deref()?;
            (t.paint[0] == Paint::Curb && r.one_way && e.lanes[0].forward).then_some((r, t))
        })
        .collect();
    let edge = |(r, t): (&Ribbon, &Traced), s: f64| {
        let (p, n) = r.at(s);
        (p - n * t.border(0, s), n)
    };
    let lines: Vec<Vec<DVec2>> = halves
        .iter()
        .map(|&h| h.0.s.iter().map(|&s| edge(h, s).0).collect())
        .collect();
    let mut out = Vec::new();
    for &h in &halves {
        let len = h.0.len();
        let (from, to) = h.1.shown(len);
        for (a, b) in [(0.0, from), (to, len)] {
            if !(LAP..LONG).contains(&(b - a)) {
                continue;
            }
            let n = (b - a).ceil();
            let across: Vec<Option<[DVec2; 2]>> = (0..=n as usize)
                .map(|k| {
                    let (p, way) = edge(h, a + (b - a) * k as f64 / n);
                    let far = lines.iter().filter_map(|l| oncoming(l, p, way));
                    let far = far.min_by(f64::total_cmp).filter(|&d| d < WIDE)?;
                    Some([p - way * LAP, p + way * (far + LAP)])
                })
                .collect();
            out.extend(across.windows(2).filter_map(|w| {
                let ([p, q], [r, s]) = (w[0]?, w[1]?);
                Some(shape([p, r, s, q]))
            }));
        }
    }
    out
}

/// Meters beside a track which pavement leaves free, except at crossings.
const CLEAR: f64 = 2.3;
/// Streets this far below a track pass under a bridge.
const BELOW: f64 = 2.0;
/// Farthest edge of a sidewalk from the pavement of the street.
const BESIDE: f64 = 6.5;

/// Whether the middle of a street or path meets a track.
fn crosses(road: &[DVec2], track: &[DVec2]) -> bool {
    /// Streets split at the track, a rounding error away.
    const MEETS: f64 = 0.3;
    let (lo, hi) = track.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| {
        (lo.min(*p - MEETS), hi.max(*p + MEETS))
    });
    road.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        if a.max(b).cmplt(lo).any() || a.min(b).cmpgt(hi).any() {
            return false;
        }
        let across = |t: &[DVec2]| {
            let (d, e) = (b - a, t[1] - t[0]);
            d.perp_dot(t[0] - a) * d.perp_dot(t[1] - a) < 0.0
                && e.perp_dot(a - t[0]) * e.perp_dot(b - t[0]) < 0.0
        };
        [a, b].iter().any(|p| distance(track, *p) < MEETS) || track.windows(2).any(across)
    })
}

/// Whether a track ends on a street, at an angle.  The next piece of the track
/// may be the only one which meets the middle.
fn ends_on(road: &Ribbon, track: &[DVec2]) -> bool {
    /// Sine of the least angle.
    const ANGLE: f64 = 0.35;
    let n = track.len();
    if n < 2 {
        return false;
    }
    [(track[0], track[1]), (track[n - 1], track[n - 2])]
        .iter()
        .any(|&(end, next)| {
            let along = (next - end).normalize_or_zero();
            (1..road.p.len()).any(|i| {
                let (a, b) = (road.p[i - 1], road.p[i]);
                let half = road.half[i - 1].max(road.half[i]);
                let turn = (b - a).normalize_or_zero().perp_dot(along);
                turn.abs() > ANGLE && distance(&[a, b], end) < half
            })
        })
}

/// Whether `p` lies within `room` meters of a road's pavement.
fn reaches(roads: &[&Ribbon], p: DVec2, room: f64) -> bool {
    roads.iter().any(|r| {
        let half = r.half.iter().copied().fold(0.0, f64::max);
        distance(&r.p, p) < half + room
    })
}

/// Stretches of a track where `blocked` holds, given a point, the way to the
/// left, and the height of the rails.
fn blocked_stretches(t: &Track, blocked: impl Fn(DVec2, DVec2, f64) -> bool) -> Vec<(f64, f64)> {
    const STEP: f64 = 1.0;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut start = 0.0;
    for (w, z) in t.p.windows(2).zip(t.z.windows(2)) {
        let len = w[0].distance(w[1]);
        let side = (w[1] - w[0]).normalize_or_zero().perp();
        let n = (len / STEP).ceil().max(1.0);
        for i in 0..n as usize {
            let k = (i as f64 + 0.5) / n;
            if blocked(w[0].lerp(w[1], k), side, z[0] + (z[1] - z[0]) * k) {
                let (a, b) = (i as f64 / n, (i + 1) as f64 / n);
                let (a, b) = (start + len * a, start + len * b);
                match out.last_mut() {
                    Some(l) if a - l.1 < 1e-6 => l.1 = b,
                    _ => out.push((a, b)),
                }
            }
        }
        start += len;
    }
    out
}

/// Whether a triangle of the ground beside a path to a tunnel is a wall.
fn upright([a, b, c]: [DVec3; 3]) -> bool {
    /// Rise for each meter, and in all.
    const STEEP: f64 = 1.6;
    const LEAST: f64 = 0.12;
    let n = (b - a).cross(c - a);
    let rise = a.z.max(b.z).max(c.z) - a.z.min(b.z).min(c.z);
    rise > LEAST && n.truncate().length() > STEEP * n.z.abs()
}

/// Outline of the stretch `s` of a track, `half` wide on each side.
fn along(p: &[DVec2], s: (f64, f64), half: f64) -> Vec<DVec2> {
    let mut mid: Vec<DVec2> = Vec::new();
    let mut start = 0.0;
    for w in p.windows(2) {
        let len = w[0].distance(w[1]).max(1e-9);
        let (a, b) = (s.0.max(start), s.1.min(start + len));
        if a < b {
            for t in [a, b] {
                let q = w[0].lerp(w[1], (t - start) / len);
                if mid.last().is_none_or(|l| l.distance(q) > 0.02) {
                    mid.push(q);
                }
            }
        }
        start += len;
    }
    let n = super::ribbon::normals(&mid);
    let side = |k: f64| mid.iter().zip(&n).map(move |(&q, &n)| q + n * k);
    let mut out: Vec<DVec2> = side(-half).collect();
    let mut far: Vec<DVec2> = side(half).collect();
    far.reverse();
    out.extend(far);
    out
}

impl Inputs<'_> {
    fn layout(&self) -> Layout {
        let g = &*self.builder.roads;
        let base = self.level == Level::Base;
        let holes: Vec<Lookup> = if base {
            self.tile
                .holes
                .iter()
                .map(|h| Lookup::new(&poly(h, self.origin)))
                .collect()
        } else {
            vec![]
        };
        let mut ribbons: Vec<Ribbon> = self
            .edges
            .iter()
            .map(|&(e, _)| {
                let drift = self.builder.drift(e);
                let r = Ribbon::new(g, e, self.origin, &drift, |p| {
                    holes.iter().any(|h| h.contains(p))
                });
                r.paved(&g.edges[e.ix()], &drift)
            })
            .collect();
        for (r, &(e, drawn)) in ribbons.iter_mut().zip(&self.edges) {
            if !drawn {
                // A ramp may loop back under the bridge which it leaves.
                let e = &g.edges[e.ix()];
                r.reach = [e.from, e.to].map(|n| {
                    let mut edges = g.nodes[n.ix()].edges.iter();
                    if edges.any(|&x| self.builder.part(x) == self.part) {
                        APPROACH
                    } else {
                        0.0
                    }
                });
            }
        }
        // Only streets lie below the terrain, between walls.
        for r in ribbons.iter_mut().filter(|r| r.minor) {
            if r.trench.iter().filter(|t| **t).count() * 3 > r.p.len() {
                (r.minor, r.curbed) = (false, true);
            }
        }
        let slabs = if base { self.slabs() } else { vec![] };
        let mut aprons = if base { self.aprons() } else { vec![] };
        aprons.extend(slabs.iter().cloned());
        for (_, r) in &aprons {
            let inside = Lookup::new(r);
            // Lanes of a loop are part of one street.
            for r in ribbons.iter_mut().filter(|r| r.minor) {
                let held = r.p.iter().filter(|p| inside.contains(**p)).count();
                if held * 10 > r.p.len() * 7 {
                    (r.minor, r.curbed) = (false, true);
                }
            }
        }
        let index: Vec<usize> = (0..ribbons.len()).filter(|&i| self.edges[i].1).collect();
        let drawn: Vec<&Ribbon> = index.iter().map(|&i| &ribbons[i]).collect();
        let tracks: Vec<Track> = self
            .rails
            .iter()
            .map(|&(r, _)| {
                let e = &self.builder.rails.edges[r.ix()];
                Track {
                    p: e.points.iter().map(|&q| xy(q) - self.origin).collect(),
                    z: e.points.iter().map(|q| q[2] as f64).collect(),
                    in_street: e.in_street,
                    panels: vec![],
                    clear: vec![],
                    mouths: [e.from, e.to].map(|n| {
                        let rails = &self.builder.rails;
                        let on = &rails.nodes[n.ix()].edges;
                        !e.tunnel && on.iter().any(|o| rails.edges[o.ix()].tunnel)
                    }),
                }
            })
            .collect();

        let mut nodes: Vec<NodeIx> = self
            .edges
            .iter()
            .filter(|e| e.1)
            .flat_map(|(e, _)| [g.edges[e.ix()].from, g.edges[e.ix()].to])
            .collect();
        nodes.sort();
        nodes.dedup();
        let near = |p: DVec2, m: f64| {
            p.cmpge(DVec2::splat(-m)).all() && p.cmple(DVec2::splat(TILE_SIZE + m)).all()
        };
        let corners: Vec<Corner> = nodes
            .iter()
            .filter(|n| near(xy(g.nodes[n.ix()].pos) - self.origin, 50.0))
            .flat_map(|&n| self.builder.corners(n, self.part, self.origin))
            .collect();
        // Lap over neighbors, to close the seams at bends.
        let lap = |r: &Ribbon| {
            [0, 1].map(|k| match r.caps[k] {
                Cap::Open => self.lap(r, k),
                _ => self.wedge(r, k),
            })
        };
        let outlines = |minor: bool| {
            let mut parts: Vec<Contour> = drawn
                .iter()
                .filter(|r| r.minor == minor)
                .flat_map(|r| {
                    let ends = lap(r);
                    r.stretches(CLIP)
                        .into_iter()
                        .map(move |k| shape(r.outline(k, 0.0, ends)))
                })
                .collect();
            parts.extend(
                corners
                    .iter()
                    .filter(|c| c.minor == minor)
                    // A ring which crosses itself would cancel pavement.
                    .flat_map(|c| Region::union(&[shape(c.outline.iter().copied())]).contours),
            );
            parts
        };
        let mut parts = outlines(false);
        parts.extend(self.joints(&drawn, &nodes, street));
        // Narrow strips between freeway roads.
        let buffers = |pick: &dyn Fn(&RoadEdge) -> bool| -> Vec<Contour> {
            let roads: Vec<Contour> = drawn
                .iter()
                .filter(|r| r.planar && pick(&g.edges[r.edge as usize]))
                .flat_map(|r| {
                    let r = *r;
                    r.stretches(CLIP)
                        .into_iter()
                        .map(move |k| shape(r.outline(k, 0.02, [0.5; 2])))
                })
                .collect();
            let roads = Region::union(&roads);
            let closed = roads.offset(STRIP / 2.0).offset(-STRIP / 2.0);
            closed.minus(&roads).tidy(2.0, 0.008).offset(0.05).contours
        };
        parts.extend(buffers(&|_| true));
        parts.extend(past_medians(g, &drawn));
        // Close slivers between carriageways, and round median noses.
        let seal = |r: Region| {
            let r = r.tidy(0.2, 0.008).offset(0.4);
            r.tidy(0.2, 0.008).offset(-0.4)
        };
        // Decks pinch where a ramp's line leads to the middle of a wider road.
        let around = |pick: &dyn Fn(&RoadNode) -> bool| {
            let circles: Vec<Contour> = nodes
                .iter()
                .map(|n| &g.nodes[n.ix()])
                .filter(|n| {
                    let here = |e: &&EdgeIx| self.builder.part(**e) == self.part;
                    !base && n.edges.iter().filter(here).count() > 2 && pick(n)
                })
                .map(|n| {
                    let at = xy(n.pos) - self.origin;
                    let turn = |k| DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / 16.0);
                    shape((0..16).map(|k| at + turn(k) * FORK))
                })
                .collect();
            Region::union(&circles)
        };
        let forks = around(&|_| true);
        let squares = around(&|n| n.junction.is_some());
        let fill = |r: Region| {
            if forks.contours.is_empty() {
                return r;
            }
            let mut parts = r.offset(GORE).offset(-GORE).and(&forks).contours;
            parts.extend(r.contours);
            Region::union(&parts)
        };
        if !base {
            parts.extend(self.necks(&drawn, &nodes));
        }
        let rail_strip = |half: f64, pick: &dyn Fn(&Track) -> bool| -> Vec<Contour> {
            tracks
                .iter()
                .filter(|t| pick(t) && t.p.len() > 1)
                .map(|t| {
                    let n = super::ribbon::normals(&t.p);
                    let l = (0..t.p.len()).map(|i| t.p[i] - n[i] * half);
                    shape(l.chain((0..t.p.len()).rev().map(|i| t.p[i] + n[i] * half)))
                })
                .collect()
        };
        let paved = Region::union(&parts);
        let (mut islands, slim) = self.islands(&drawn, &nodes);
        // A curb beside the lanes ends where the trains need the room.
        let trains = Region::union(&rail_strip(TRACKWAY + 0.5, &|t| base && t.in_street));
        islands.extend(Region::union(&slim).minus(&paved).minus(&trains).contours);
        let mut pavement = seal(fill(paved));
        pavement.contours.retain(|h| {
            let raised = Region {
                contours: vec![h.iter().rev().copied().collect()],
            };
            !(-ISLAND..0.0).contains(&area(h)) || !raised.offset(-THIN / 2.0).contours.is_empty()
        });
        let mut trackway = rail_strip(TRACKWAY, &|t| t.in_street);
        if base && !trackway.is_empty() {
            // Pave the gap between the tracks and the lanes, too.
            let within = |r: f64| Region::union(&rail_strip(TRACKWAY + r, &|t| t.in_street));
            let mut parts = trackway.clone();
            parts.extend(pavement.and(&within(8.0)).contours);
            let closed = Region::union(&parts).offset(1.6).offset(-1.6);
            let near = closed.and(&within(3.5));
            parts = trackway.clone();
            trackway.extend(near.minus(&pavement).tidy(0.1, 0.0).contours);
            parts.extend(near.contours);
            parts.append(&mut pavement.contours);
            pavement = Region::union(&parts);
        }
        let mut parts: Vec<Contour> = aprons.iter().flat_map(|a| a.1.contours.clone()).collect();
        let apron = Region::union(&parts);
        if !parts.is_empty() {
            parts.append(&mut pavement.contours.clone());
            let mut joined = Region::union(&parts);
            // Slivers between a turn and the lanes are pavement, too.
            joined.contours.retain(|h| {
                let real = |r: &Region| r.contours.iter().any(|c| (area(c) - area(h)).abs() < 0.5);
                !(-SLIVER..0.0).contains(&area(h)) || real(&apron) || real(&pavement)
            });
            pavement = joined;
        }
        let platforms = Region::union(&self.platforms(&drawn));
        islands.extend(platforms.contours.iter().cloned());
        let islands = Region::union(&islands);
        let pavement = pavement
            .tidy(1.0, FINE.1)
            .minus(&islands)
            .tidy(FINE.0, FINE.1);
        let curbs = if base { self.curbs() } else { vec![] };
        let strips = |of: &dyn Fn(&Curb) -> Vec<DVec2>| -> Vec<Contour> {
            curbs.iter().map(|c| shape(of(c))).collect()
        };
        let pavement = if curbs.is_empty() {
            pavement
        } else {
            let raised = Region::union(&strips(&Curb::raised));
            let mut parts = strips(&Curb::paved);
            parts.extend(pavement.minus(&raised).contours);
            Region::union(&parts).tidy(FINE.0, FINE.1)
        };
        // Asphalt runs through the junctions with other pavement.
        let paved = |s: Surface| {
            let mut parts: Vec<Contour> = drawn
                .iter()
                .filter(|r| !r.minor)
                .flat_map(|r| {
                    let r = *r;
                    let parts = self.builder.paved_as(r, s).into_iter();
                    parts.map(move |(a, b)| r.cut(a, b))
                })
                .flat_map(|r| {
                    let parts = r.stretches(CLIP).into_iter();
                    let parts = parts.map(|k| shape(r.outline(k, 0.3, [0.02; 2])));
                    parts.collect::<Vec<_>>()
                })
                .collect();
            parts.extend(buffers(&|e| e.surface == s));
            Region::union(&parts)
        };
        let mut surfaces = Vec::new();
        let [poured, rolled] = if base {
            self.mixed_junctions(&nodes)
        } else {
            Default::default()
        };
        let asphalt = paved(Surface::Asphalt).minus(&poured);
        for s in [
            Surface::Concrete,
            Surface::Pavers,
            Surface::Gravel,
            Surface::Dirt,
        ] {
            let mut r = paved(s).minus(&asphalt).minus(&rolled).minus(&poured);
            if s == Surface::Concrete && !poured.contours.is_empty() {
                r.contours.extend(poured.contours.iter().cloned());
                r = Region::union(&r.contours);
            }
            let open = aprons.iter().filter(|a| a.0 == s);
            let open: Vec<Contour> = open.flat_map(|a| a.1.contours.clone()).collect();
            if !open.is_empty() {
                r.contours
                    .extend(Region::union(&open).minus(&asphalt).contours);
                r = Region::union(&r.contours);
            }
            let poured = curbs.iter().filter(|c| c.surface == s);
            let mut poured: Vec<Contour> = poured.map(|c| shape(c.paved())).collect();
            let slabs = slabs.iter().filter(|x| x.0 == s);
            poured.extend(slabs.flat_map(|x| x.1.contours.iter().cloned()));
            if !poured.is_empty() {
                r.contours.extend(poured);
                r = Region::union(&r.contours);
            }
            if !r.contours.is_empty() {
                surfaces.push((s, r.tidy(1.0, 0.03)));
            }
        }
        if !surfaces.is_empty() {
            let mut rolled = [asphalt.contours, rolled.contours].concat();
            let turns = aprons.iter().filter(|a| a.0 == Surface::Asphalt);
            rolled.extend(turns.flat_map(|a| a.1.contours.iter().cloned()));
            let rolled = Region::union(&rolled);
            close_seams(&pavement, &rolled, &mut surfaces);
        }
        let mut parts = outlines(true);
        parts.extend(self.joints(&drawn, &nodes, minor));
        let drive = Region::union(&parts).tidy(FINE.0, FINE.1);

        // Crosswalks lead to ramps.
        let crossings = if base { self.crossings(&nodes) } else { vec![] };
        let ramps: Vec<Ramp> = crossings
            .iter()
            .flat_map(|c| {
                let d = (c.ends[1] - c.ends[0]).normalize_or_zero();
                [(0, -d), (1, d)].map(|(k, d)| (c.ends[k] - self.origin, d, c.along, c.past[k]))
            })
            .filter(|c| near(c.0, 20.0))
            .filter_map(|(p, d, t, past)| {
                let past = past?;
                // Pavement may go on to the nominal edge where people stop
                // before that.
                let (p, reach) = (p + d * past.min(0.0), past.abs() + 1.0);
                // Where a side street opens at the end, people walk to the
                // closest corner.
                let beside = [0.0, 1.5, -1.5, 3.0, -3.0, 5.0, -5.0, 7.0, -7.0];
                beside
                    .iter()
                    .find_map(|s| curb_hit(&pavement, p + t * *s, d, reach))
            })
            .filter(|r| {
                tracks
                    .iter()
                    .all(|t| distance(&t.p, r.at) > SLAB_HALF + RAMP_HALF)
            })
            .collect();

        let mut walks: Vec<Contour> = Vec::new();
        for r in &drawn {
            let e = &g.edges[r.edge as usize];
            if r.minor {
                continue;
            }
            let lawn = self.lawn(e);
            for (flag, side) in [(e.sidewalk_left, 1.0), (e.sidewalk_right, -1.0)] {
                if flag {
                    walks.extend(
                        r.stretches(CLIP)
                            .into_iter()
                            .map(|k| shape(r.strip(k, side, lawn, lawn + WALK + CURB_BACK))),
                    );
                }
            }
        }
        for c in corners.iter().filter(|c| !c.minor) {
            let served = drawn.iter().any(|r| {
                let e = &g.edges[r.edge as usize];
                (e.sidewalk_left || e.sidewalk_right)
                    && [0, r.p.len() - 1]
                        .iter()
                        .any(|&i| r.p[i].distance(c.center) < c.radius + r.half[i] + 25.0)
            });
            if served {
                let mut o = c.arc(0.0);
                o.extend(c.arc(WALK + CURB_BACK).into_iter().rev());
                walks.push(shape(o));
            }
        }
        if base {
            let raised = self.tile.areas.iter();
            let raised = raised.filter(|a| a.kind == AreaKind::Platform && a.base.is_none());
            walks.extend(raised.flat_map(|a| poly(&a.shape, self.origin).contours));
        }
        walks.extend(strips(&Curb::raised));
        for r in &ramps {
            walks.push(shape(r.rect(-0.1, RAMP_LENGTH + 0.6, [RAMP_HALF + 0.3; 2])));
        }
        let (mut cycles, mut trails) = (Vec::new(), Vec::new());
        let paths: Vec<Ribbon> = self
            .paths
            .iter()
            .map(|&e| match base {
                true => Ribbon::new(g, e, self.origin, &Drift::default(), |_| false),
                false => self.builder.path(e, self.origin),
            })
            .collect();
        for r in &paths {
            let edge = &g.edges[r.edge as usize];
            for k in r.stretches(CLIP) {
                let o = shape(r.outline(k, 0.0, [0.3; 2]));
                match (edge.class, edge.surface) {
                    (_, Surface::Dirt | Surface::Gravel) => trails.push(o),
                    (RoadClass::Cycleway, _) => cycles.push(o),
                    _ => walks.push(o),
                }
            }
        }

        // Pavement beside a track ends at the ballast.
        let mut clear = vec![vec![]; tracks.len()];
        let mut open = Region::default();
        let crossers: Vec<Vec<&Ribbon>> = tracks
            .iter()
            .map(|t| {
                let all = drawn.iter().copied().chain(&paths);
                all.filter(|_| base && !t.in_street)
                    .filter(|r| crosses(&r.p, &t.p) || ends_on(r, &t.p))
                    .collect()
            })
            .collect();
        if base {
            let mut parts = pavement.contours.clone();
            parts.extend(drive.contours.iter().cloned());
            let paved = Lookup::new(&Region { contours: parts });
            let mut parts = Vec::new();
            for ((t, over), list) in tracks.iter().zip(&crossers).zip(&mut clear) {
                if t.in_street {
                    continue;
                }
                let blocked = |p: DVec2, side: DVec2, z: f64| {
                    let sides = [-CLEAR, 0.0, CLEAR].map(|k| p + side * k);
                    near(p, CLIP)
                        && sides.iter().any(|q| paved.contains(*q))
                        && !reaches(over, p, 3.5)
                        && !drawn.iter().any(|r| {
                            let below = |i: usize| r.z[i] < z - BELOW;
                            (0..r.p.len()).any(below) && reaches(&[*r], p, CLEAR)
                        })
                };
                *list = blocked_stretches(t, blocked);
                parts.extend(list.iter().map(|&s| shape(along(&t.p, s, CLEAR))));
            }
            open = Region::union(&parts);
        }
        let (pavement, drive) = if open.contours.is_empty() {
            (pavement, drive)
        } else {
            let cut = |r: Region| r.minus(&open).tidy(FINE.0, FINE.1);
            (cut(pavement), cut(drive))
        };

        let mut parts = rail_strip(SLAB_HALF, &|_| true);
        parts.extend(trackway);
        let slab = Region::union(&parts).tidy(FINE.0, FINE.1);
        let mut ballast = Region::default();
        let mut panel = Region::default();
        let mut panels = vec![vec![]; tracks.len()];
        if base {
            ballast = Region::union(&rail_strip(BALLAST_HALF, &|t| !t.in_street))
                .offset(1.0)
                .offset(-1.0)
                .tidy(1.0, FINE.1);
            let mut parts = pavement.contours.clone();
            for p in [&walks, &cycles, &trails, &drive.contours] {
                parts.extend(p.iter().cloned());
            }
            let crossed = Lookup::new(&Region { contours: parts });
            let mut parts = Vec::new();
            for ((t, over), list) in tracks.iter().zip(&crossers).zip(&mut panels) {
                if !t.in_street {
                    *list = crossed_stretches(&t.p, |p| {
                        near(p, CLIP) && crossed.contains(p) && reaches(over, p, BESIDE)
                    });
                    parts.extend(list.iter().map(|&s| shape(along(&t.p, s, PANEL_HALF))));
                }
            }
            // Pave between the tracks, too.
            panel = Region::union(&parts)
                .offset(1.0)
                .offset(-1.0)
                .tidy(1.0, FINE.1);
        }

        let cut = base.then(|| {
            let (sunken, paths) = (&self.builder.sunken, &self.paths);
            Cut::new(sunken, g, paths, self.origin, &pavement, along)
        });
        let mut gravel = Region::default();
        if base {
            let open = drawn.iter().filter(|r| {
                let e = &self.builder.roads.edges[r.edge as usize];
                !r.minor && !r.curbed && e.class != RoadClass::Busway
            });
            let parts: Vec<Contour> = open
                .flat_map(|r| {
                    r.stretches(CLIP)
                        .into_iter()
                        .map(|k| shape(r.outline(k, GRAVEL, [0.3; 2])))
                })
                .collect();
            gravel = Region::union(&parts)
                .offset(0.6)
                .offset(-0.6)
                .tidy(1.0, 0.05);
        }

        // Decks and tunnels end at their edges.
        let deck = (!base).then(|| {
            let mut parts: Vec<Contour> = Vec::new();
            for r in &drawn {
                let e = &g.edges[r.edge as usize];
                let w = |f: bool| if f { WALK + CURB_BACK } else { 0.0 };
                let (l, rt) = (w(e.sidewalk_left), w(e.sidewalk_right));
                for k in r.stretches(CLIP) {
                    parts.push(shape(r.outline(k.clone(), PARAPET, [0.0; 2])));
                    parts.push(shape(r.strip(k.clone(), 1.0, 0.0, l + PARAPET)));
                    parts.push(shape(r.strip(k, -1.0, 0.0, rt + PARAPET)));
                }
            }
            for r in &paths {
                for k in r.stretches(CLIP) {
                    parts.push(shape(r.outline(k, 0.3, [0.0; 2])));
                }
            }
            parts.extend(rail_strip(2.4, &|_| true));
            // The curves at corners carry the parapet and the walk, too.
            let curves: Vec<Contour> = corners
                .iter()
                .map(|c| shape(c.outline.iter().copied()))
                .collect();
            if !curves.is_empty() {
                let curves = Region::union(&curves).offset(PARAPET);
                parts.extend(curves.contours);
                parts.extend(walks.iter().cloned());
            }
            parts.extend(pavement.contours.iter().cloned());
            // Real decks cut the corners of intersections, and long vehicles
            // use that room.
            let whole = fill(Region::union(&parts));
            let mut corners = whole.offset(CHAMFER).offset(-CHAMFER).and(&squares);
            corners.contours.extend(whole.contours);
            let deck = seal(Region::union(&corners.contours)).tidy(1.0, FINE.1);
            if self.level == Level::Bridge && self.edges.is_empty() && self.rails.is_empty() {
                // A path which crosses a road at an angle leaves slivers.
                let rest = deck.minus(&self.beside(&paths));
                let wide = rest.offset(-0.3).offset(0.5);
                rest.and(&wide).tidy(1.0, FINE.1)
            } else {
                deck
            }
        });
        let areas: Vec<(Region, AreaKind, Option<f32>)> = if base {
            self.tile
                .areas
                .iter()
                .filter(|a| !matches!(a.kind, AreaKind::Platform | AreaKind::Roadway))
                .map(|a| (poly(&a.shape, self.origin).tidy(4.0, 0.15), a.kind, a.base))
                .collect()
        } else {
            vec![]
        };
        let union = |p: &[Contour]| Region::union(p).tidy(FINE.0, FINE.1);
        let (walk, cycle, trail) = (union(&walks), union(&cycles), union(&trails));
        // On the ground, paths follow the terrain; decks follow the paths.
        let mut drawn = index;
        if !base {
            drawn.extend(ribbons.len()..ribbons.len() + paths.len());
            ribbons.extend(paths);
        }
        let tracks = tracks
            .into_iter()
            .zip(panels)
            .zip(clear)
            .map(|((t, panels), clear)| Track { panels, clear, ..t })
            .collect();
        Layout {
            drawn,
            ribbons,
            tracks,
            pavement,
            apron,
            platforms: platforms.offset(GUTTER + 0.1),
            surfaces,
            drive,
            walk,
            cycle,
            trail,
            slab,
            panel,
            ballast,
            gravel,
            deck,
            areas,
            ramps,
            creeks: if base {
                let height = self.relief.map(|r| |p| r.at(p));
                creeks(
                    self.tile,
                    height.as_ref().map(|h| h as &dyn Fn(DVec2) -> f64),
                )
            } else {
                vec![]
            },
            curbs,
            cut: cut.flatten(),
            bores: if base {
                self.bores()
            } else {
                Region::default()
            },
        }
    }

    /// Measured slabs.
    fn slabs(&self) -> Vec<(Surface, Region)> {
        super::slabs_near(self.origin)
            .map(|s| {
                let ring = s.ring.iter().map(|&p| p - self.origin);
                (s.surface, Region::union(&[shape(ring)]))
            })
            .collect()
    }

    /// Pavement at the height of the paths' decks.  The map draws a path closer
    /// than a wide road leaves room for.
    fn beside(&self, paths: &[Ribbon]) -> Region {
        const LEVEL: f64 = 1.0;
        let (b, g) = (self.builder, &*self.builder.roads);
        let decks: Vec<(DVec2, f64)> = paths
            .iter()
            .flat_map(|r| {
                (1..r.p.len()).flat_map(move |i| {
                    [0.0, 0.5, 1.0].map(|t| {
                        let z = r.z[i - 1] + (r.z[i] - r.z[i - 1]) * t;
                        (r.p[i - 1].lerp(r.p[i], t), z)
                    })
                })
            })
            .collect();
        let near = DVec2::splat(CLIP);
        let edges = b.edges_within(self.origin - near, self.origin + TILE_SIZE + near);
        let mut parts = Vec::new();
        for e in edges {
            let road = &g.edges[e.ix()];
            if !drivable(road.class) || road.tunnel {
                continue;
            }
            let r = Ribbon::new(g, e, self.origin, &b.drift(e), |_| false);
            for i in 1..r.p.len() {
                let d = r.p[i] - r.p[i - 1];
                let level = decks.iter().any(|&(p, z)| {
                    let along = (p - r.p[i - 1]).dot(d) / d.length_squared().max(1e-9);
                    let along = along.clamp(0.0, 1.0);
                    let road = r.z[i - 1] + (r.z[i] - r.z[i - 1]) * along;
                    p.distance(r.p[i - 1] + d * along) < r.half[i] + 5.0 && (road - z).abs() < LEVEL
                });
                if level {
                    parts.push(shape(r.outline(i - 1..=i, 0.02, [0.02; 2])));
                }
            }
        }
        Region::union(&parts)
    }

    /// Bridges in and around the tile: those of trains, and with `streets` all.
    fn spans(&self, streets: bool) -> Vec<Span> {
        /// Past the pavement.
        const SIDE: f64 = 0.6;
        /// From the middle of a track to the edge of its deck.
        const TRACK: f64 = 2.4;
        let near = DVec2::splat(20.0);
        let top = DVec2::splat(TILE_SIZE) + near;
        let b = self.builder;
        let (lo, hi) = (self.origin - near, self.origin + top);
        let edges = b.edges_within(lo, hi).into_iter().filter(|_| streets);
        let edges = edges.map(|e| &b.roads.edges[e.ix()]);
        let edges = edges.filter(|e| e.bridge);
        let roads = edges.map(|e| (&e.points[..], f64::from(e.width()) / 2.0, 0.0));
        let tracks = b.rails_within(lo, hi).into_iter();
        let tracks = tracks.map(|e| &b.rails.edges[e.ix()]);
        let tracks = tracks.filter(|e| e.bridge);
        let rails = tracks.map(|e| (&e.points[..], TRACK, BALLAST));
        let mut out = Vec::new();
        for (points, half, down) in roads.chain(rails) {
            let p: Vec<DVec2> = points.iter().map(|&q| xy(q) - self.origin).collect();
            let mut s = vec![0.0];
            for w in p.windows(2) {
                s.push(s[s.len() - 1] + w[0].distance(w[1]));
            }
            let len = s[s.len() - 1];
            for i in 1..p.len() {
                let ends = [i - 1, i];
                let [a, z] = ends.map(|k| p[k]);
                if a.max(z).cmplt(-near).any() || a.min(z).cmpgt(top).any() {
                    continue;
                }
                out.push(Span {
                    ends: [a, z],
                    z: ends.map(|k| f64::from(points[k][2]) - down),
                    half: half + SIDE,
                    over: ends.map(|k| s[k].min(len - s[k])),
                });
            }
        }
        out
    }

    /// Pavement of bus loops, with the material of most lanes there.
    fn aprons(&self) -> Vec<(Surface, Region)> {
        let g = &*self.builder.roads;
        let areas = self.tile.areas.iter();
        areas
            .filter(|a| a.kind == AreaKind::Roadway)
            .map(|a| {
                let r = poly(&a.shape, self.origin);
                let inside = Lookup::new(&r);
                let (mut poured, mut all) = (0, 0);
                for (e, _) in &self.edges {
                    let e = &g.edges[e.ix()];
                    let held = |q: &&[f32; 3]| inside.contains(xy(**q) - self.origin);
                    let n = e.points.iter().filter(held).count();
                    all += n;
                    poured += if e.surface == Surface::Concrete { n } else { 0 };
                }
                // Pavement between lanes holds no edge.
                let beside = || {
                    let at = r.contours.first().map(|c| unsnap(c[0]) + self.origin)?;
                    let far = |e: &RoadEdge| {
                        let lines = e.points.windows(2).map(|w| {
                            let (a, b) = (xy(w[0]), xy(w[1]));
                            let t = (at - a).dot(b - a) / (b - a).length_squared().max(1e-9);
                            at.distance(a.lerp(b, t.clamp(0.0, 1.0)))
                        });
                        lines.fold(f64::MAX, f64::min)
                    };
                    let edges = self.edges.iter().map(|(e, _)| &g.edges[e.ix()]);
                    let edges = edges
                        .filter(|e| street(e.class))
                        .map(|e| (far(e), e.surface));
                    edges.min_by(|a, b| a.0.total_cmp(&b.0)).map(|e| e.1)
                };
                let concrete = if all == 0 {
                    beside() == Some(Surface::Concrete)
                } else {
                    poured * 2 > all
                };
                let s = if concrete {
                    Surface::Concrete
                } else {
                    Surface::Asphalt
                };
                (s, r)
            })
            .collect()
    }

    /// Measured curbs near the tile, in meters from the corner of the tile.
    fn curbs(&self) -> Vec<Curb> {
        super::curbs_near(self.origin)
            .map(|c| Curb {
                line: c.line.iter().map(|&p| p - self.origin).collect(),
                ..c.clone()
            })
            .collect()
    }

    /// Stretches of tunnels between the mouth and the point where the hill
    /// covers the ceiling.
    fn bores(&self) -> Region {
        /// Meters past the mouth of a tunnel for trains which stay open.
        const FACE: f64 = 2.5;
        /// Land slopes up to a street on the lid within this distance.
        const APRON: f64 = 20.0;
        let (lo, hi) = (self.origin - 9.0, self.origin + TILE_SIZE + 9.0);
        let (b, graph, tracks) = (self.builder, &self.builder.roads, &self.builder.rails);
        let roads = b.edges_within(lo, hi).into_iter();
        let roads = roads.filter(|e| !b.sunken.deep(*e)).map(|e| {
            let r = &graph.edges[e.ix()];
            let half = r.width() as f64 / 2.0 + 1.4;
            let part = drivable(r.class).then(|| b.part(e));
            (r.tunnel, &r.points, half, part, [false; 2])
        });
        let rails = b.rails_within(lo, hi).into_iter().map(|e| {
            let r = &tracks.edges[e.ix()];
            let mouths = [r.from, r.to].map(|n| {
                let on = &tracks.nodes[n.ix()].edges;
                on.iter().any(|o| !tracks.edges[o.ix()].tunnel)
            });
            (r.tunnel, &r.points, 2.9, Some(b.rail_part(e)), mouths)
        });
        // Streets on the lid of a tunnel lie higher than the graded land beside.
        let streets = b.edges_within(lo - 24.0, hi + 24.0).into_iter();
        let streets: Vec<&RoadEdge> = streets
            .map(|e| &graph.edges[e.ix()])
            .filter(|r| drivable(r.class) && !r.tunnel && !r.bridge)
            .collect();
        let street = |q: DVec2| {
            let q = q + self.origin;
            let over = streets.iter().filter_map(|r| {
                let half = r.width() as f64 / 2.0 + WALK;
                r.points.windows(2).find_map(|w| {
                    let (a, z) = (xy(w[0]), xy(w[1]));
                    let t = (q - a).dot(z - a) / a.distance_squared(z).max(1e-9);
                    let t = t.clamp(0.0, 1.0);
                    let near = q.distance_squared(a.lerp(z, t)) < half * half;
                    near.then_some(w[0][2] as f64 + (w[1][2] - w[0][2]) as f64 * t)
                })
            });
            over.fold(f64::MIN, f64::max)
        };
        let mut deepest: HashMap<u32, f64> = HashMap::new();
        let mut covers = Vec::new();
        // The station closes the ground above its lanes.
        let station = |points: &[[f32; 3]]| points.iter().any(|&q| BOULDER_JUNCTION.covers(xy(q)));
        let tunnels = roads.chain(rails).filter(|r| r.0 && !station(r.1));
        for (_, points, half, part, mouths) in tunnels {
            let line: Vec<DVec2> = points.iter().map(|&q| xy(q) - self.origin).collect();
            if cut::opened(self.origin, &line) {
                continue;
            }
            // Meters along the line, the lowest and highest points above the
            // floor, and whether the mouth is close.
            let (mut cover, mut walked, mut hill) = (Vec::new(), 0.0, f64::MIN);
            let mut lid = false;
            let whole: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
            for (w, z) in line.windows(2).zip(points.windows(2)) {
                let d = w[0].distance(w[1]);
                let k = d.ceil().max(1.0);
                let across = (w[1] - w[0]).normalize_or_zero().perp() * half;
                for i in 0..=k as usize {
                    let t = i as f64 / k;
                    let q = w[0].lerp(w[1], t);
                    let floor = z[0][2] as f64 + (z[1][2] - z[0][2]) as f64 * t;
                    let s = walked + d * t;
                    if q.min_element() < 0.0 || q.max_element() > TILE_SIZE {
                        let near = mouths[0] && s < APRON || mouths[1] && whole - s < APRON;
                        lid |= near && street(q) - floor > 3.0;
                        continue;
                    }
                    // A hillside may cover one side alone.
                    let beside = [-0.8, 0.0, 0.8].map(|o| q + across * o);
                    let land = beside.map(|q| elevation(&self.tile.terrain, q) - floor);
                    let mut over = land;
                    for (z, q) in over.iter_mut().zip(beside) {
                        // Streets at the height of the floor do not cover it.
                        let street = street(q) - floor;
                        *z = if street > 3.0 { z.max(street) } else { *z };
                    }
                    let [low, high] =
                        [f64::min, f64::max].map(|f| over.into_iter().fold(over[1], f));
                    hill = hill.max(land.into_iter().fold(land[1], f64::min));
                    let face = mouths[0] && s < FACE || mouths[1] && whole - s < FACE;
                    cover.push((s, low, high, face));
                }
                walked += d;
            }
            let deep = cover.iter().map(|c| c.1).fold(f64::MIN, f64::max);
            if let Some(part) = part {
                let d = deepest.entry(part).or_insert(deep);
                *d = d.max(deep);
            }
            covers.push((line, cover, half, part, hill, lid));
        }
        let mut out = Vec::new();
        for (line, cover, half, part, hill, lid) in covers {
            let ceiling = if hill >= CEILING {
                CEILING
            } else if lid || part.is_some_and(|p| deepest[&p] >= LOW_CEILING) {
                LOW_CEILING
            } else {
                // A passage through a building has no hill above.
                continue;
            };
            let runs = cover.split(|&(_, low, high, face)| high <= -1.0 || low >= ceiling && !face);
            for r in runs.filter(|r| r.len() > 1) {
                out.push(shape(along(
                    &line,
                    (r[0].0 - 0.8, r[r.len() - 1].0 + 0.8),
                    half,
                )));
            }
        }
        Region::union(&out).tidy(FINE.0, FINE.1)
    }

    fn build(&self, l: &Layout, full: bool) -> Sheet {
        let base = self.level == Level::Base;
        if l.deck.as_ref().is_some_and(|d| d.contours.is_empty()) {
            return Sheet::default();
        }
        let loose = |r: &Region| {
            if full {
                r.clone()
            } else {
                r.clone().tidy(ROUGH.0, ROUGH.1)
            }
        };
        let [
            pavement,
            drive,
            walk,
            cycle,
            trail,
            slab,
            panel,
            ballast,
            gravel,
        ] = [
            &l.pavement,
            &l.drive,
            &l.walk,
            &l.cycle,
            &l.trail,
            &l.slab,
            &l.panel,
            &l.ballast,
            &l.gravel,
        ]
        .map(loose);
        let deck = l.deck.as_ref().map(loose);
        let (mut pan, mut face, mut back) = Default::default();
        let mut shoulder = Region::default();
        let mut ramps: Vec<Ramp> = vec![];
        if full && !pavement.contours.is_empty() {
            pan = pavement.offset(-GUTTER).tidy(0.3, FINE.1);
            face = pavement.nudge(FACE);
            back = pavement.nudge(CURB_BACK);
        }
        if full {
            ramps = l.ramps.clone();
            shoulder = ballast.offset(0.75).tidy(1.0, FINE.1);
        }

        let frame = Region {
            contours: vec![shape([
                DVec2::ZERO,
                DVec2::new(TILE_SIZE, 0.0),
                DVec2::splat(TILE_SIZE),
                DVec2::new(0.0, TILE_SIZE),
            ])],
        };
        let ramp_region = Region {
            contours: ramps
                .iter()
                .flat_map(|r| {
                    [
                        shape(r.rect(0.0, RAMP_LENGTH, [RAMP_HALF; 2])),
                        shape(r.rect(-0.05, RAMP_LENGTH, [RAMP_HALF + RAMP_FLARE, RAMP_HALF])),
                        shape(r.rect(TACTILE.0, TACTILE.1, [RAMP_HALF - 0.05; 2])),
                    ]
                })
                .collect(),
        };
        // Where the ballast falls away from the ends of the panels.
        let falls = Region {
            contours: l
                .tracks
                .iter()
                .filter(|_| full)
                .flat_map(|t| t.panels.iter().map(move |&(a, b)| (t, a, b)))
                .map(|(t, a, b)| shape(along(&t.p, (a - PANEL_END, b + PANEL_END), BALLAST_HALF)))
                .collect(),
        };
        let labels = Labels {
            full,
            surfaces: l
                .surfaces
                .iter()
                .map(|(s, r)| (*s, Lookup::new(r)))
                .collect(),
            street: Lookup::new(&pavement),
            pan: Lookup::new(&pan),
            platforms: Lookup::new(&l.platforms),
            face: Lookup::new(&face),
            back: Lookup::new(&back),
            ballast: Lookup::new(&ballast),
            gravel: Lookup::new(&gravel),
            slab: Lookup::new(&slab),
            panel: Lookup::new(&panel),
            drive: Lookup::new(&drive),
            walk: Lookup::new(&walk),
            cycle: Lookup::new(&cycle),
            trail: Lookup::new(&trail),
            deck: deck.as_ref().map(Lookup::new),
            bores: Lookup::new(&l.bores),
            cut: match &l.cut {
                Some(c) => [&c.open, &c.rim, &c.paved].map(Lookup::new),
                None => [(); 3].map(|()| Lookup::new(&Region::default())),
            },
            covers: (l.cut.iter().flat_map(|c| &c.covers))
                .map(|(k, r)| (*k, Lookup::new(r)))
                .collect(),
            areas: l
                .areas
                .iter()
                .map(|(r, k, b)| {
                    let pts = || r.contours.iter().flatten().map(|&p| unsnap(p));
                    (
                        pts().fold(DVec2::INFINITY, DVec2::min),
                        pts().fold(DVec2::NEG_INFINITY, DVec2::max),
                        Lookup::new(r),
                        *k,
                        *b,
                    )
                })
                .collect(),
        };
        let mut field = Field::new(
            &l.ribbons,
            &l.tracks,
            ramps,
            base.then_some(&self.tile.terrain[..]),
            &l.creeks,
            Apron::new(&l.apron),
            &l.curbs,
        );
        field.relief = self.relief.filter(|_| base);
        field.cut = l.cut.as_ref();
        if base {
            let sign = |p: &&Prop| matches!(p.kind, PropKind::BusStopSign { .. });
            for p in self.tile.props.iter().filter(sign) {
                let ahead = -DVec2::from_angle(p.heading.into());
                field.add_pad(xy(p.pos) - self.origin, ahead, p.pos[2].into());
            }
        }
        if base {
            field.spans = self.spans(field.relief.is_some());
        }

        // Points that only shape the height.
        let mut points: Vec<DVec2> = Vec::new();
        let step = if full { STEP } else { STEP * 2.0 };
        if base {
            let cell = TILE_SIZE / TERRAIN_CELLS as f64;
            // Shadows come from the coarse sheet, which must not rise above the
            // fine one.
            let row = TERRAIN_CELLS + 1;
            let heights: Vec<f64> = (0..row * row)
                .map(|k| {
                    let p = DVec2::new((k % row) as f64, (k / row) as f64) * cell;
                    field.beside(p, &field.sample(p))
                })
                .collect();
            let z = |i, j| heights[j * row + i];
            // Triangles may run any way past a point left out.
            let bends = |i: usize, j: usize| {
                let ways = [(1, 0), (0, 1), (1, 1), (1, -1)];
                ways.into_iter().any(|(a, b): (isize, isize)| {
                    let at = |k: isize| {
                        let (x, y) = (i as isize + a * k, j as isize + b * k);
                        let on = 0..row as isize;
                        (on.contains(&x) && on.contains(&y)).then(|| z(x as usize, y as usize))
                    };
                    let (Some(p), Some(q)) = (at(-1), at(1)) else {
                        return false;
                    };
                    (z(i, j) - (p + q) / 2.0).abs() > SLACK / 3.0
                })
            };
            for j in 0..=TERRAIN_CELLS {
                for i in 0..=TERRAIN_CELLS {
                    if !full && (i % 2 > 0 || j % 2 > 0) && !bends(i, j) {
                        continue;
                    }
                    let p = DVec2::new(i as f64, j as f64) * cell;
                    let edge = i % TERRAIN_CELLS == 0 || j % TERRAIN_CELLS == 0;
                    if edge || !labels.back.contains(p) && !labels.street.contains(p) {
                        points.push(p);
                    }
                }
            }
            // Both sheets must split a twisted cell the same way.
            for j in 0..TERRAIN_CELLS {
                for i in 0..TERRAIN_CELLS {
                    let twist = z(i, j) + z(i + 1, j + 1) - z(i + 1, j) - z(i, j + 1);
                    let p = (DVec2::new(i as f64, j as f64) + 0.5) * cell;
                    let open = !labels.back.contains(p) && !labels.street.contains(p);
                    if twist.abs() / 2.0 > SLACK / 3.0 && open {
                        points.push(p);
                    }
                }
            }
        }
        if let Some(relief) = self.relief.filter(|_| base) {
            let near = self.streets();
            let far = FAR_ROUGHNESS;
            let (finest, slack) = if full {
                (1, ROUGHNESS)
            } else {
                (4, (far.0, far.1))
            };
            let slack = |p| {
                let d = near.at(p);
                if d < relief::FAR {
                    slack.0 + slack.1 * d
                } else {
                    far.2
                }
            };
            let open = |p: &DVec2| {
                let l = &labels;
                ![&l.back, &l.street, &l.gravel]
                    .iter()
                    .any(|l| l.contains(*p))
            };
            points.extend(relief.points(finest, slack).into_iter().filter(open));
        }
        for &r in &l.drawn {
            let r = &l.ribbons[r];
            points.extend(resample(&r.p, step));
            // The same height reaches the edge of pavement which touches a road
            // above or below.
            for q in resample(&r.p, 2.0).into_iter().filter(|_| full && !r.minor) {
                let Some((half, n)) = r.across(q) else {
                    continue;
                };
                for side in [-1.0, 1.0] {
                    let at = |o: f64| q + n * (side * (half + o));
                    if field.parts(at(0.0)) {
                        points.extend([-0.55, -0.1, 0.1, 0.55].map(at));
                    }
                }
            }
            // Pavements that merge leave no outline across a mouth, so pin the
            // height there.
            for end in (0..2).filter(|&k| full && !r.minor && r.mouths[k]) {
                points.extend(mouth(r, end));
            }
        }
        for t in &l.tracks {
            points.extend(resample(&t.p, step));
        }
        if let Some(cut) = &l.cut {
            points.extend(
                cut.points()
                    .into_iter()
                    .filter(|p| !labels.street.contains(*p) && !labels.back.contains(*p)),
            );
        }
        if full {
            points.extend(field.pad_points());
            let dry = |p: &DVec2| !labels.gravel.contains(*p) && !labels.back.contains(*p);
            points.extend(l.creeks.iter().flat_map(|c| c.points()).filter(dry));
        }
        let sides = Region {
            contours: if full {
                sides(l, &field, &labels.street)
            } else {
                vec![]
            },
        };
        let mut lines: Vec<&Region> = vec![
            &frame, &pavement, &pan, &face, &back, &walk, &cycle, &trail, &drive, &slab, &ballast,
            &gravel, &shoulder, &panel, &falls,
        ];
        lines.extend(deck.iter());
        lines.extend(l.surfaces.iter().map(|s| &s.1));
        lines.push(&ramp_region);
        if let Some(c) = &l.cut {
            lines.extend([&c.open, &c.rim, &c.paved]);
            lines.extend(c.covers.iter().map(|c| &c.1));
        }
        let shared = lines.len();
        lines.push(&sides);
        lines.extend(l.areas.iter().map(|a| &a.0));
        lines.push(&l.bores);
        let mut sheet = self.mesh(&field, &labels, &lines, shared, points, step);
        if base && !full {
            sink(&mut sheet, self.relief, &labels.cut[1]);
        }
        sheet
    }

    /// Distances from the streets around the tile.
    fn streets(&self) -> Nearness {
        let (lo, hi) = (
            self.origin - relief::FAR,
            self.origin + TILE_SIZE + relief::FAR,
        );
        let g = &*self.builder.roads;
        let lines: Vec<Vec<DVec2>> = self
            .builder
            .road_index
            .within(lo, hi)
            .into_iter()
            .map(|e| &g.edges[e as usize])
            .filter(|e| street(e.class) && !e.tunnel)
            .map(|e| e.points.iter().map(|&p| xy(p) - self.origin).collect())
            .collect();
        Nearness::new(lines.iter().map(|l| &l[..]))
    }

    /// Meters to run past the mouth of a bridge or a tunnel, to close the
    /// outside of a bend there.
    fn wedge(&self, r: &Ribbon, end: usize) -> f64 {
        let g = &*self.builder.roads;
        let e = &g.edges[r.edge as usize];
        let node = if end == 0 { e.from } else { e.to };
        let away = |e: &RoadEdge| {
            let p = &e.points;
            let (a, b) = if e.from == node {
                (p[0], p[1])
            } else {
                (p[p.len() - 1], p[p.len() - 2])
            };
            (xy(b) - xy(a)).normalize_or_zero()
        };
        let here = away(e);
        let half = r.half[if end == 0 { 0 } else { r.half.len() - 1 }];
        let bend = g.nodes[node.ix()]
            .edges
            .iter()
            .map(|x| &g.edges[x.ix()])
            .filter(|x| (x.bridge || x.tunnel) && drivable(x.class))
            .map(|x| away(x).perp_dot(here).abs())
            .fold(0.0, f64::max);
        wedge(half, bend)
    }

    /// Meters to run past an end, so that consecutive ribbons at a bend
    /// overlap.
    fn lap(&self, r: &Ribbon, end: usize) -> f64 {
        let g = &*self.builder.roads;
        let e = &g.edges[r.edge as usize];
        let node = if end == 0 { e.from } else { e.to };
        let count = g.nodes[node.ix()]
            .edges
            .iter()
            .filter(|x| drivable(g.edges[x.ix()].class))
            .count();
        if count > 1 { 0.05 } else { 0.0 }
    }

    /// Tapers from the ends of wide roads into the narrower roads which go on
    /// at a fork, where the lanes part.
    fn necks(&self, drawn: &[&Ribbon], nodes: &[NodeIx]) -> Vec<Contour> {
        let g = &*self.builder.roads;
        let by_edge: HashMap<u32, &Ribbon> = drawn.iter().map(|r| (r.edge, *r)).collect();
        let mut out = Vec::new();
        for n in nodes {
            // Middle, outward direction, half width, and length of each edge.
            let mut ends: Vec<(DVec2, DVec2, f64, f64)> = Vec::new();
            for e in &g.nodes[n.ix()].edges {
                let Some(r) = by_edge.get(&e.0).filter(|r| !r.minor) else {
                    continue;
                };
                let k = r.p.len();
                if g.edges[e.ix()].from == *n {
                    ends.push((r.p[0], (r.p[1] - r.p[0]).normalize(), r.half[0], r.len()));
                } else {
                    let d = (r.p[k - 2] - r.p[k - 1]).normalize();
                    ends.push((r.p[k - 1], d, r.half[k - 1], r.len()));
                }
            }
            if ends.len() < 3 {
                continue;
            }
            for &(o, a, wide, _) in &ends {
                for &(at, b, half, len) in &ends {
                    if a.dot(b) > -0.8 || half + 0.3 > wide {
                        continue;
                    }
                    let far = ((wide - half) * 10.0).clamp(8.0, 45.0).min(len);
                    let (p, q) = (b.perp() * wide, b.perp() * half);
                    out.push(shape([o - p, at + b * far - q, at + b * far + q, o + p]));
                }
            }
        }
        out
    }

    /// Wedges that close the outside of bends at nodes.
    fn joints(
        &self,
        drawn: &[&Ribbon],
        nodes: &[NodeIx],
        pick: impl Fn(RoadClass) -> bool,
    ) -> Vec<Contour> {
        let g = &*self.builder.roads;
        let by_edge: HashMap<u32, &Ribbon> = drawn.iter().map(|r| (r.edge, *r)).collect();
        let mut out = Vec::new();
        for n in nodes {
            // Outward direction and half width of each edge's end.
            let mut ends: Vec<(DVec2, DVec2, f64)> = Vec::new();
            for e in &g.nodes[n.ix()].edges {
                let Some(r) = by_edge.get(&e.0) else { continue };
                let a = &g.edges[e.ix()];
                if !pick(a.class) {
                    continue;
                }
                let k = r.p.len();
                if a.from == *n {
                    ends.push((r.p[0], (r.p[1] - r.p[0]).normalize(), r.half[0]));
                }
                if a.to == *n {
                    ends.push((
                        r.p[k - 1],
                        (r.p[k - 2] - r.p[k - 1]).normalize(),
                        r.half[k - 1],
                    ));
                }
            }
            for i in 0..ends.len() {
                for j in i + 1..ends.len() {
                    let ((c, a, ha), (z, b, hb)) = (ends[i], ends[j]);
                    let bend = a.dot(-b);
                    if !(-0.2..0.9998).contains(&bend) {
                        continue;
                    }
                    // The outside of the bend is where the perpendiculars
                    // part.
                    let side = if a.perp_dot(b) > 0.0 { -1.0 } else { 1.0 };
                    let (na, nb) = (a.perp() * side * ha, -b.perp() * side * hb);
                    let mut arc = vec![c - (na + nb) * 0.25, c + na];
                    let sweep = na.angle_to(nb);
                    let k = (sweep.abs() / 0.25).ceil().max(1.0) as usize;
                    for m in 1..k {
                        let t = m as f64 / k as f64;
                        arc.push(
                            c.lerp(z, t)
                                + DVec2::from_angle(sweep * t).rotate(na.normalize())
                                    * (ha + (hb - ha) * t),
                        );
                    }
                    arc.push(z + nb);
                    out.push(shape(arc));
                }
            }
        }
        out
    }

    /// Middles of the junctions where pavements meet: those of concrete, and
    /// those of asphalt.  The most important street decides.
    fn mixed_junctions(&self, nodes: &[NodeIx]) -> [Region; 2] {
        let g = &*self.builder.roads;
        let mut js: Vec<JunctionIx> = nodes
            .iter()
            .filter_map(|n| g.nodes[n.ix()].junction)
            .collect();
        js.sort();
        js.dedup();
        let mut out: [Vec<Contour>; 2] = Default::default();
        for j in js {
            let arms = self.builder.arms(j);
            let edge = |a: &Arm| {
                let &(e, outward) = a.chain.first()?;
                let surface = self.builder.pavement_at(e, outward);
                let e = &g.edges[e.ix()];
                // A street runs through where ramps of a freeway end.
                Some(((e.link, e.class as u8), surface))
            };
            let mut kinds = arms.iter().filter_map(edge).map(|e| e.1);
            let first = kinds.next();
            if kinds.all(|k| Some(k) == first) {
                continue;
            }
            let Some(best) = arms.iter().filter_map(edge).map(|e| e.0).min() else {
                continue;
            };
            let concrete = arms
                .iter()
                .filter_map(edge)
                .filter(|e| e.0 == best)
                .all(|e| e.1 == Surface::Concrete);
            let quads: Vec<Contour> = arms
                .iter()
                .filter(|a| !a.path.is_empty())
                .map(|a| {
                    let ends = [a.path.at(0.0), a.path.at(a.trim)];
                    let [a, b] = ends.map(|(p, t, half)| {
                        let n = t.perp() * (half + 0.4);
                        (p - self.origin - n, p - self.origin + n)
                    });
                    shape([a.0, b.0, b.1, a.1])
                })
                .collect();
            let middle = Region::union(&quads).offset(13.0).offset(-13.0);
            out[usize::from(!concrete)].extend(middle.contours);
        }
        out.map(|c| Region::union(&c))
    }

    /// Raised platforms beside bus lanes.
    fn platforms(&self, drawn: &[&Ribbon]) -> Vec<Contour> {
        let mut seen = HashSet::new();
        drawn
            .iter()
            .filter_map(|r| platform::Span::new(&self.builder.roads, EdgeIx(r.edge)))
            .filter(|span| seen.insert(span.first()))
            .map(|span| {
                let outline = span.outline(self.builder);
                shape(outline.into_iter().map(|p| p - self.origin))
            })
            .collect()
    }

    /// Other raised medians that the lane list carries inside one roadway, and
    /// strips on the left of traced halves, whose medians may be slimmer than the
    /// gaps which close between roadways.
    fn islands(&self, drawn: &[&Ribbon], nodes: &[NodeIx]) -> (Vec<Contour>, Vec<Contour>) {
        let g = &*self.builder.roads;
        // Meters to leave open at the ends of edges, and whether the end is
        // the start of the edge.
        let mut open: HashMap<(EdgeIx, bool), f64> = HashMap::new();
        let mut stripes: HashMap<(EdgeIx, bool), Stripes> = HashMap::new();
        let mut js: Vec<JunctionIx> = nodes
            .iter()
            .filter_map(|n| g.nodes[n.ix()].junction)
            .collect();
        js.sort();
        js.dedup();
        for arm in js.iter().flat_map(|&j| self.builder.arms(j)) {
            let mut clear = platform::clear(arm);
            let mut base = 0.0;
            for &(e, outward) in &arm.chain {
                let len = super::ribbon::length(&g.edges[e.ix()]);
                if let Some(w) = arm.stripes(outward, base).filter(|w| w.at < len) {
                    stripes.entry((e, outward)).or_insert(w);
                }
                base += len;
            }
            for &(e, outward) in &arm.chain {
                if clear <= 0.0 {
                    break;
                }
                let d = open.entry((e, outward)).or_default();
                *d = d.max(clear);
                clear -= super::ribbon::length(&g.edges[e.ix()]);
            }
        }
        let mut out = Vec::new();
        let mut slim = Vec::new();
        for r in drawn {
            let ix = EdgeIx(r.edge);
            let e = &g.edges[ix.ix()];
            let drift = self.builder.drift(ix);
            let runs_on = |node| {
                let next = continuation(g, ix, node);
                next.is_some_and(|n| has_median(&g.edges[n.ix()]))
            };
            let junction = |n: NodeIx| g.nodes[n.ix()].junction;
            let inner = junction(e.from).is_some() && junction(e.from) == junction(e.to);
            if inner && e.traced.is_none() || super::ribbon::platform(e).is_some() {
                continue;
            }
            if let Some(t) = &e.traced {
                self.traced_islands(ix, r, t, &stripes, &mut out, &mut slim);
                continue;
            }
            let clear = |node, start| {
                let least = if runs_on(node) { -1.0 } else { ISLAND_CLEAR };
                open.get(&(ix, start)).map_or(least, |d| d.max(least))
            };
            let (from, to) = (clear(e.from, true), clear(e.to, false));
            for (i, l) in e.lanes.iter().enumerate() {
                if l.kind != LaneKind::Median {
                    continue;
                }
                // Meters of pavement left on each side; a slim island only
                // parts a bike lane from the street.
                let inset = if l.width < 1.2 { 0.1 } else { 0.3 };
                // The lanes on both sides leave the room.
                let side = |j: Option<usize>, sign: f64, s: f64| {
                    let (j, sign) = match j.filter(|&j| j < e.lanes.len()) {
                        Some(j) => (j, sign),
                        None => (i, -sign),
                    };
                    let (left, right) = drift.sides(e, j, s);
                    if sign < 0.0 { left } else { right }
                };
                let sides: Vec<(DVec2, DVec2)> = (0..r.p.len())
                    .filter(|&k| r.s[k] > from && r.s[k] < r.len() - to)
                    .filter_map(|k| {
                        let a = side(i.checked_sub(1), 1.0, r.s[k]) + inset;
                        let b = side(Some(i + 1), -1.0, r.s[k]) - inset;
                        (b - a > (2.0 * inset).max(0.3))
                            .then(|| (r.center(k) - r.n[k] * a, r.center(k) - r.n[k] * b))
                    })
                    .collect();
                if sides.len() > 1 {
                    let left = sides.iter().map(|p| p.0);
                    out.push(shape(left.chain(sides.iter().rev().map(|p| p.1))));
                }
            }
        }
        (out, slim)
    }

    /// Medians and islands of one edge, from where the trace shows them to where
    /// the trace ends them.
    fn traced_islands(
        &self,
        ix: EdgeIx,
        r: &Ribbon,
        t: &Traced,
        stripes: &HashMap<(EdgeIx, bool), Stripes>,
        out: &mut Vec<Contour>,
        slim: &mut Vec<Contour>,
    ) {
        /// Width of the strip on the left of a half.
        const WIDTH: f64 = 0.42;
        /// Narrowest median with curbs, in meters.
        const LEAST: f64 = 0.3;
        let e = &self.builder.roads.edges[ix.ix()];
        let len = r.len();
        let ends = [(e.from, true), (e.to, false)].map(|(node, start)| {
            let crossed = self.builder.midblock(node).is_some();
            let here = crossed.then_some(Stripes {
                at: 0.0,
                slope: 0.0,
            });
            here.or(stripes.get(&(ix, start)).copied())
        });
        let strip = |sides: &dyn Fn(f64) -> (f64, f64)| -> Vec<Contour> {
            let middle = |s: f64| {
                let (a, b) = sides(s);
                f64::midpoint(a, b)
            };
            let mut found = Vec::new();
            for (a, b) in Stripes::leave(ends, len, t.shown(len), middle) {
                let inside = r.s.iter().copied().filter(|&s| s > a + 0.1 && s < b - 0.1);
                let at = |s: f64| {
                    let (p, n) = r.at(s);
                    let (x, y) = sides(s);
                    (y - x > LEAST).then(|| (p - n * x, p - n * y))
                };
                let all = std::iter::once(a).chain(inside).chain([b]);
                let line: Vec<(DVec2, DVec2)> = all.filter_map(at).collect();
                if line.len() > 1 {
                    let left = line.iter().map(|p| p.0);
                    found.push(shape(left.chain(line.iter().rev().map(|p| p.1))));
                }
            }
            found
        };
        if t.paint[0] == Paint::Curb && r.one_way && e.lanes[0].forward {
            let left = |s: f64| t.border(0, s);
            slim.extend(strip(&|s| (left(s) - WIDTH, left(s))));
        }
        for (i, l) in e.lanes.iter().enumerate() {
            if l.kind == LaneKind::Median {
                out.extend(strip(&|s| (t.border(i, s), t.border(i + 1, s))));
            }
        }
        let corners = |c: &Vec<Vec2>| shape(c.iter().map(|p| p.as_dvec2() - self.origin));
        out.extend(t.islands.iter().map(corners));
    }

    /// Meters of grass between the curb and the walk, as in Denver's older
    /// neighborhoods.
    fn lawn(&self, e: &RoadEdge) -> f64 {
        let old = xy(e.points[0]).length() < DOWNTOWN;
        match e.class {
            RoadClass::Residential | RoadClass::Tertiary if old => 1.9,
            _ => 0.05,
        }
    }

    /// Crosswalks in the tile, in world meters.
    fn crossings(&self, nodes: &[NodeIx]) -> Vec<Crosswalk> {
        let g = &*self.builder.roads;
        let mut js: Vec<JunctionIx> = nodes
            .iter()
            .filter_map(|n| g.nodes[n.ix()].junction)
            .collect();
        js.sort();
        js.dedup();
        let mut out: Vec<Crosswalk> = js
            .iter()
            .flat_map(|&j| self.builder.crosswalks(j))
            .collect();
        out.extend(nodes.iter().filter_map(|&n| self.builder.midblock(n)));
        out
    }

    /// Triangulates the tile along `lines`.  Neighboring tiles know the first
    /// `shared` of the lines, too.
    fn mesh(
        &self,
        field: &Field,
        labels: &Labels,
        lines: &[&Region],
        shared: usize,
        points: Vec<DVec2>,
        step: f64,
    ) -> Sheet {
        let size = TILE_SIZE;
        let inside = |p: DVec2| p.cmpge(DVec2::ZERO).all() && p.cmple(DVec2::splat(size)).all();
        let mut plan = Arrangement::default();
        let border = |p: DVec2| p.min_element() == 0.0 || p.max_element() == size;
        let mut common: HashSet<u32> = HashSet::new();
        for (r, region) in lines.iter().enumerate() {
            for c in &region.contours {
                let Some(&last) = c.last() else { continue };
                let mut a = unsnap(last);
                for &q in c {
                    let b = unsnap(q);
                    if let Some((p, q)) = clip(a, b, size) {
                        // The frame gains points only where the terrain has
                        // them, so that neighbors agree.
                        let on_frame = r == 0;
                        let k = if on_frame {
                            (p.distance(q) / (size / TERRAIN_CELLS as f64)).round()
                        } else {
                            (p.distance(q) / step).ceil()
                        }
                        .max(1.0) as usize;
                        let mut add = |p: DVec2| {
                            let i = plan.add(p);
                            if r < shared && border(plan.point(i)) {
                                common.insert(i);
                            }
                            i
                        };
                        let first = add(p);
                        let rest: Vec<u32> = (1..=k)
                            .map(|i| add(p.lerp(q, i as f64 / k as f64)))
                            .collect();
                        let mut prev = first;
                        for next in rest {
                            if next != prev {
                                plan.segments.push([prev, next]);
                                prev = next;
                            }
                        }
                    }
                    a = b;
                }
            }
        }
        for p in points {
            if inside(p) {
                plan.add(p);
            }
        }
        // The neighbor finds the same places.
        for i in 0..=size as u32 {
            let t = f64::from(i);
            for p in [(t, 0.0), (t, size), (0.0, t), (size, t)].map(DVec2::from) {
                if field.roads_part(p) {
                    common.insert(plan.add(p));
                }
            }
        }
        plan.resolve();
        let verts = (0..plan.points.len() as u32).map(|i| {
            let p = plan.point(i);
            Point2::new(p.x, p.y)
        });
        let edges = plan.segments.iter().map(|s| s.map(|i| i as usize));
        let mut cdt: Mesh =
            Mesh::try_bulk_load_cdt(verts.collect(), edges.collect(), |_| {}).unwrap_or_default();
        if labels.full {
            follow(&mut cdt, field, &labels.street);
        }

        // Flood the faces between constraints, and label each patch once.
        let faces = cdt.num_inner_faces() + 1;
        let mut patch = vec![u32::MAX; faces];
        let mut kinds: Vec<Option<(Ground, bool)>> = Vec::new();
        // What grows beside the planted medians in the same patch.
        let mut beside: Vec<Option<Ground>> = Vec::new();
        let mut stack = Vec::new();
        let mut parts: Vec<(f64, DVec2)> = Vec::new();
        for f in cdt.inner_faces() {
            if patch[f.fix().index()] != u32::MAX {
                continue;
            }
            let id = kinds.len() as u32;
            patch[f.fix().index()] = id;
            stack.push(f.fix());
            let mut best = (0.0, DVec2::ZERO);
            parts.clear();
            while let Some(f) = stack.pop() {
                let f = cdt.face(f);
                let c = f.center();
                let part = (f.area(), DVec2::new(c.x, c.y));
                if part.0 > best.0 {
                    best = part;
                }
                parts.push(part);
                for e in f.adjacent_edges() {
                    if cdt.is_constraint_edge(e.as_undirected().fix()) {
                        continue;
                    }
                    if let Some(n) = e.rev().face().as_inner()
                        && patch[n.fix().index()] == u32::MAX
                    {
                        patch[n.fix().index()] = id;
                        stack.push(n.fix());
                    }
                }
            }
            let mut kind = self.label(field, labels, best.1);
            let mut other = None;
            if let Some((ground @ Ground::Median { planted: true }, _)) = &mut kind {
                let whole: f64 = parts.iter().map(|p| p.0).sum();
                let bed = parts.iter().filter(|p| planted(&field.sample(p.1)));
                let share = bed.map(|p| p.0).sum::<f64>() / whole;
                let land = Ground::Land(labels.area(best.1));
                if share < 0.15 {
                    *ground = land;
                } else if share < 0.85 {
                    other = Some(land);
                }
            }
            kinds.push(kind);
            beside.push(other);
        }

        let count = cdt.num_vertices();
        let at: Vec<DVec2> = cdt
            .vertices()
            .map(|v| DVec2::new(v.position().x, v.position().y))
            .collect();
        let samples: Vec<Sample> = at.iter().map(|&p| field.sample(p)).collect();
        let mut on_road = vec![false; count];
        let mut water = vec![f32::NAN; count];
        let mut used = vec![false; count];
        let mut triangles = Vec::with_capacity(faces);
        let corner = |i: u32| {
            let i = i as usize;
            at[i].extend(field.beside(at[i], &samples[i]))
        };
        for f in cdt.inner_faces() {
            let Some((mut ground, paved)) = kinds[patch[f.fix().index()] as usize] else {
                continue;
            };
            let v = f.vertices().map(|v| v.fix().index() as u32);
            let c = f.center();
            let c = DVec2::new(c.x, c.y);
            if let Some(land) = beside[patch[f.fix().index()] as usize]
                && !planted(&field.sample(c))
            {
                ground = land;
            }
            // Rings around the pavement change along their length, as do the sides
            // of a cut.
            if labels.side(c) {
                if field.cut.is_some_and(|cut| cut.opens(c)) {
                    continue;
                }
                ground = match upright(v.map(corner)) {
                    true => Ground::Wall,
                    false if labels.walk.contains(c) => Ground::Sidewalk,
                    false if labels.cycle.contains(c) => Ground::Path,
                    false => Ground::Land(None),
                };
            } else if labels.cut[0].contains(c) && upright(v.map(corner)) {
                ground = Ground::Wall;
            } else if matches!(
                ground,
                Ground::CurbFace
                    | Ground::CurbTop
                    | Ground::Shoulder
                    | Ground::Wall
                    | Ground::Gutter
            ) {
                let near = v.map(|i| (at[i as usize], &samples[i as usize]));
                match ring(field, labels, c, near) {
                    Some(Ground::Shoulder) if self.mall(near[0].1) => ground = Ground::Paving,
                    Some(k) => ground = k,
                    None => continue,
                }
            }
            for i in v {
                used[i as usize] = true;
                on_road[i as usize] |= paved;
            }
            if ground == Ground::Land(Some(AreaKind::Water))
                && let Some(b) = labels.water(c)
            {
                for i in v {
                    water[i as usize] = b;
                }
            }
            // Only pavement needs to know its road.
            let mut edge = None;
            if matches!(ground, Ground::Road(_) | Ground::Gutter) {
                let e = v.map(|i| samples[i as usize].edge);
                let one = e[0] == e[1] && e[1] == e[2];
                let owner = if one { e[0] } else { field.sample(c).edge };
                edge = owner.map(EdgeIx);
            }
            triangles.push(Triangle { v, ground, edge });
        }
        let mut positions: Vec<Vec3> = (0..count)
            .map(|i| {
                let (p, s) = (at[i], &samples[i]);
                let z = if !used[i] {
                    0.0
                } else if on_road[i] {
                    s.road
                } else if !water[i].is_nan() {
                    water[i] as f64
                } else {
                    field.beside(p, s)
                };
                Vec3::new(p.x as f32, p.y as f32, z as f32)
            })
            .collect();
        // The neighbor lacks the other points on the border, so they lie on the
        // lines between the common ones.
        for (axis, at_side) in [(0, 0.0), (0, size), (1, 0.0), (1, size)] {
            let mut side: Vec<usize> = (0..count).filter(|&i| at[i][axis] == at_side).collect();
            side.sort_by(|&a, &b| at[a][1 - axis].total_cmp(&at[b][1 - axis]));
            let mut last: Option<usize> = None;
            for (k, &i) in side.iter().enumerate() {
                if common.contains(&(i as u32)) {
                    last = Some(i);
                    continue;
                }
                let next = side[k..].iter().find(|&&j| common.contains(&(j as u32)));
                if let (Some(a), Some(&b)) = (last, next)
                    && used[a]
                    && used[b]
                {
                    let t = (at[i] - at[a]).length() / (at[b] - at[a]).length();
                    positions[i].z = positions[a].z + (positions[b].z - positions[a].z) * t as f32;
                }
            }
        }
        Sheet {
            part: self.part,
            level: self.level,
            ..compact(positions, triangles)
        }
    }

    /// Whether buses and people share granite pavers here, as on 16th Street.
    fn mall(&self, s: &Sample) -> bool {
        s.street < 9.0
            && s.edge.is_some_and(|e| {
                let e = &self.builder.roads.edges[e as usize];
                e.class == RoadClass::Busway && e.surface == Surface::Pavers
            })
    }

    /// Kind of the patch around `p`, and whether the patch is pavement at the
    /// road's height.  `None` leaves an opening.
    fn label(&self, field: &Field, l: &Labels, p: DVec2) -> Option<(Ground, bool)> {
        if l.deck.as_ref().is_some_and(|d| !d.contains(p)) {
            return None;
        }
        let s = field.sample(p);
        let base = self.level == Level::Base;
        if base && !l.street.contains(p) && l.bores.contains(p) {
            return None;
        }
        let full = l.full;
        let mall = self.mall(&s);
        let land = |s: &Sample| match s.median {
            _ if mall => Ground::Paving,
            // Platforms and islands between the lanes of one roadway.
            _ if s.street < -0.25 => Ground::Median { planted: false },
            _ if planted(s) => Ground::Median { planted: true },
            Some(gap) if s.curb > 0.5 && gap <= 2.6 => Ground::Median { planted: false },
            _ => Ground::Land(l.area(p)),
        };
        if l.street.contains(p) {
            if l.slab.contains(p) || l.panel.contains(p) {
                return Some((Ground::TrackSlab, true));
            }
            let curb = || s.street > -GUTTER - 0.1 || l.platforms.contains(p);
            if base && full && !l.pan.contains(p) && curb() {
                return Some((Ground::Gutter, true));
            }
            return Some((Ground::Road(l.surface(p)), true));
        }
        if !base {
            if l.slab.contains(p) {
                return Some((Ground::TrackSlab, true));
            }
            return Some((Ground::Sidewalk, false));
        }
        if l.panel.contains(p) {
            return Some((Ground::TrackSlab, false));
        }
        if l.cut[0].contains(p)
            && let Some((cover, _)) = l.covers.iter().find(|c| c.1.contains(p))
        {
            return match cover {
                Cover::Ballast => Some((Ground::Ballast, false)),
                Cover::Land => Some((Ground::Land(None), false)),
                Cover::Opening => None,
            };
        }
        if let Some(r) = s.rail
            && r.clear > 0.0
            && (BALLAST_HALF..CLEAR).contains(&r.distance)
            && s.road - r.z > 0.4
        {
            return Some((Ground::Wall, false));
        }
        if full && l.face.contains(p) {
            let ramp = field.ramps.iter().any(|r| r.opens(p));
            return Some((
                if ramp {
                    Ground::CurbRamp
                } else {
                    Ground::CurbFace
                },
                false,
            ));
        }
        for r in &field.ramps {
            let d = p - r.at;
            let (u, v) = (d.dot(r.up), d.perp_dot(r.up).abs());
            if (0.0..RAMP_LENGTH).contains(&u) && v < RAMP_HALF {
                if (TACTILE.0..TACTILE.1).contains(&u) && v < RAMP_HALF - 0.05 {
                    return Some((Ground::Tactile, false));
                }
                return Some((Ground::CurbRamp, false));
            }
        }
        let drive = l.drive.contains(p);
        if full && l.back.contains(p) && !drive {
            return Some((Ground::CurbTop, false));
        }
        if l.side(p) {
            return Some((Ground::Wall, false));
        }
        if l.slab.contains(p) && !l.ballast.contains(p) {
            return Some((Ground::TrackSlab, false));
        }
        if drive {
            if s.curb > 0.5 && s.street < 2.2 || l.walk.contains(p) && s.street < 8.0 {
                return Some((Ground::Sidewalk, false));
            }
            return Some((Ground::Road(Surface::Asphalt), false));
        }
        if l.ballast.contains(p) {
            return Some((Ground::Ballast, false));
        }
        if let Some(r) = s.rail
            && !r.in_street
            && r.distance < BALLAST_HALF + 0.8
            && s.street > 0.5
        {
            return Some((Ground::Ballast, false));
        }
        if l.cycle.contains(p) {
            return Some((Ground::Path, false));
        }
        if l.walk.contains(p) {
            return Some((
                if mall {
                    Ground::Paving
                } else {
                    Ground::Sidewalk
                },
                false,
            ));
        }
        if l.trail.contains(p) {
            return Some((Ground::Trail, false));
        }
        let [open, _, paved] = &l.cut;
        if open.contains(p) && paved.contains(p) {
            return Some((Ground::Sidewalk, false));
        }
        if s.curb < 0.5 && l.gravel.contains(p) {
            return Some((Ground::Shoulder, false));
        }
        Some((land(&s), false))
    }
}

/// Whether a bed of plants fills the ground between the two directions of a
/// street.
fn planted(s: &Sample) -> bool {
    s.curb > 0.5 && s.street >= -0.25 && s.median.is_some_and(|gap| gap > 2.6 && gap < 9.0)
}

/// Kind of a triangle in the gutter, on the curb's face, or on top of the curb,
/// from the samples at the corners.  `None` leaves an opening.
fn ring(field: &Field, l: &Labels, center: DVec2, near: [(DVec2, &Sample); 3]) -> Option<Ground> {
    let curb = near.iter().map(|n| n.1.curb).sum::<f64>() / 3.0;
    if l.street.contains(center) {
        return Some(if curb > 0.5 {
            Ground::Gutter
        } else {
            Ground::Road(l.surface(center))
        });
    }
    if !l.face.contains(center) {
        return Some(if curb > 0.3 {
            Ground::CurbTop
        } else {
            Ground::Shoulder
        });
    }
    let caps = || near.iter().filter_map(|n| n.1.cap);
    if caps().any(|c| c.0 == Cap::Tunnel) {
        return None;
    }
    if field.ramps.iter().any(|r| r.opens(center)) {
        return Some(Ground::CurbRamp);
    }
    let height = || {
        near.iter()
            .map(|(p, s)| field.curb(*p, s))
            .fold(0.0, f64::max)
    };
    Some(if near.iter().filter(|n| n.1.trench).count() > 1 {
        Ground::Wall
    } else if curb <= 0.3 || caps().next().is_some() {
        Ground::Shoulder
    } else if height() > 0.05 {
        Ground::CurbFace
    } else {
        Ground::CurbTop
    })
}

/// Detectable warning plate, in meters up the ramp.
const TACTILE: (f64, f64) = (0.2, 0.81);

/// Meters between the end of a raised median and the end of the road.
const ISLAND_CLEAR: f64 = 2.0;

fn has_median(e: &RoadEdge) -> bool {
    e.lanes.iter().any(|l| l.kind == LaneKind::Median)
}

/// Gives pavement outside the strips of the roads, e.g., wedges at bends and
/// rounded corners, the surface which borders most of the outline.
fn close_seams(pavement: &Region, asphalt: &Region, surfaces: &mut [(Surface, Region)]) {
    const BESIDE: f64 = 0.1;
    const STEP: f64 = 0.5;
    let mut known = asphalt.contours.clone();
    known.extend(surfaces.iter().flat_map(|s| s.1.contours.iter().cloned()));
    let bare = pavement.minus(&Region::union(&known)).tidy(0.05, 0.0);
    let mut lookups = vec![Lookup::new(asphalt)];
    lookups.extend(surfaces.iter().map(|s| Lookup::new(&s.1)));
    let mut seams: Vec<Vec<Contour>> = vec![vec![]; lookups.len()];
    for c in bare.contours.into_iter().filter(|c| area(c) > 0.0) {
        let mut borders = vec![0.0; lookups.len()];
        for (i, &q) in c.iter().enumerate() {
            let (a, b) = (unsnap(c[(i + c.len() - 1) % c.len()]), unsnap(q));
            let out = -(b - a).normalize_or_zero().perp() * BESIDE;
            let n = (a.distance(b) / STEP).ceil();
            for k in 0..n as usize {
                let p = a.lerp(b, (k as f64 + 0.5) / n) + out;
                if let Some(i) = lookups.iter().position(|l| l.contains(p)) {
                    borders[i] += a.distance(b) / n;
                }
            }
        }
        let most = (0..borders.len()).max_by(|&a, &b| borders[a].total_cmp(&borders[b]));
        if let Some(i) = most.filter(|&i| borders[i] > 0.0) {
            seams[i].push(c);
        }
    }
    for ((_, r), seams) in surfaces.iter_mut().zip(seams.into_iter().skip(1)) {
        if !seams.is_empty() {
            let seams = Region { contours: seams }.offset(0.05).minus(asphalt);
            r.contours.extend(seams.contours);
            *r = Region::union(&r.contours).tidy(1.0, 0.03);
        }
    }
}

impl Labels {
    /// Whether `p` lies in the upright side of a cut.
    fn side(&self, p: DVec2) -> bool {
        self.cut[1].contains(p) && !self.cut[0].contains(p)
    }

    fn surface(&self, p: DVec2) -> Surface {
        self.surfaces
            .iter()
            .find(|s| s.1.contains(p))
            .map_or(Surface::Asphalt, |s| s.0)
    }

    fn area(&self, p: DVec2) -> Option<AreaKind> {
        let inside = |(lo, hi, r): (&DVec2, &DVec2, &Lookup)| {
            p.cmpge(*lo).all() && p.cmple(*hi).all() && r.contains(p)
        };
        let mut areas = self.areas.iter().rev();
        areas.find(|a| inside((&a.0, &a.1, &a.2))).map(|a| a.3)
    }

    fn water(&self, p: DVec2) -> Option<f32> {
        self.areas
            .iter()
            .rev()
            .find(|(lo, hi, r, k, _)| {
                *k == AreaKind::Water && p.cmpge(*lo).all() && p.cmple(*hi).all() && r.contains(p)
            })
            .and_then(|a| a.4)
    }
}

/// Curb ramp where a ray across the street meets the curb, at most `past` meters
/// beyond the end of the crosswalk.
fn curb_hit(pavement: &Region, end: DVec2, d: DVec2, past: f64) -> Option<Ramp> {
    const INSIDE: f64 = 1.5;
    let start = end - d * INSIDE;
    let reach = past + INSIDE;
    let mut best: Option<(f64, DVec2)> = None;
    for c in &pavement.contours {
        let Some(&last) = c.last() else { continue };
        let mut a = unsnap(last);
        for &q in c {
            let b = unsnap(q);
            let e = b - a;
            let clear = (a.min(b) - start).max(start - a.max(b)).max_element();
            let det = if clear > reach { 0.0 } else { d.perp_dot(e) };
            // Outlines run counterclockwise, so the outside is to the right.
            if det > 1e-9 {
                let t = (a - start).perp_dot(e) / det;
                let u = (a - start).perp_dot(d) / det;
                if (0.0..=1.0).contains(&u)
                    && (0.0..reach).contains(&t)
                    && best.is_none_or(|b| t < b.0)
                {
                    best = Some((t, -e.perp().normalize()));
                }
            }
            a = b;
        }
    }
    let (t, out) = best?;
    // Ramps run square to the curb, turned toward the crosswalk.
    let up = (out + d * 0.6).normalize();
    Some(Ramp {
        at: start + d * t,
        up,
    })
}

fn resample(p: &[DVec2], step: f64) -> Vec<DVec2> {
    let mut out = vec![p[0]];
    let mut last = p[0];
    for w in p.windows(2) {
        let len = w[0].distance(w[1]);
        let k = (len / step).ceil().max(1.0) as usize;
        for i in 1..=k {
            let q = w[0].lerp(w[1], i as f64 / k as f64);
            if q.distance(last) > step * 0.35 {
                out.push(q);
                last = q;
            }
        }
    }
    out
}

/// Edges of roads within one sheet of pavement, where roads run side by side
/// or overlap.  Along these lines the ground passes from one road to the
/// other.
fn sides(l: &Layout, field: &Field, pavement: &Lookup) -> Vec<Contour> {
    const EVERY: f64 = 2.0;
    /// Meters past the tile, which clips the lines.
    const MARGIN: f64 = 8.0;
    /// Closer than this, the outline of the pavement serves.
    const CLOSE: f64 = 0.3;
    let near = |q: DVec2| {
        q.cmpge(DVec2::splat(-MARGIN)).all() && q.cmple(DVec2::splat(TILE_SIZE + MARGIN)).all()
    };
    let mut out = Vec::new();
    // There and back.
    let mut close = |line: &mut Vec<DVec2>| {
        if line.len() > 1 {
            let back = line.iter().rev().skip(1).copied();
            out.push(shape(line.iter().copied().chain(back)));
        }
        line.clear();
    };
    for &i in &l.drawn {
        let r = &l.ribbons[i];
        if r.minor {
            continue;
        }
        for side in [-1.0, 1.0] {
            let at = |k: usize| r.p[k] + r.n[k] * (side * r.half[k]);
            let mut line: Vec<DVec2> = Vec::new();
            let mut last = None;
            for k in 1..r.p.len() {
                let (a, b) = (at(k - 1), at(k));
                let dir = (r.p[k] - r.p[k - 1]).normalize_or_zero();
                let past = dir.perp() * (side * CLOSE);
                let n = (a.distance(b) / EVERY).ceil().max(1.0) as usize;
                for j in usize::from(k > 1)..=n {
                    let q = a.lerp(b, j as f64 / n as f64);
                    if near(q) && pavement.contains(q + past) && field.beside_road(i, q, dir) {
                        if line.is_empty() || j == n {
                            line.push(q);
                            last = None;
                        } else {
                            last = Some(q);
                        }
                    } else {
                        line.extend(last.take());
                        close(&mut line);
                    }
                }
            }
            line.extend(last.take());
            close(&mut line);
        }
    }
    out
}

/// Part of a segment inside the tile square.
fn clip(a: DVec2, b: DVec2, size: f64) -> Option<(DVec2, DVec2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-d.x, a.x),
        (d.x, size - a.x),
        (-d.y, a.y),
        (d.y, size - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else if p < 0.0 {
            t0 = t0.max(q / p);
        } else {
            t1 = t1.min(q / p);
        }
    }
    (t0 < t1).then(|| {
        let fix = |v: DVec2| v.clamp(DVec2::ZERO, DVec2::splat(size));
        (
            if t0 == 0.0 { a } else { fix(a + d * t0) },
            if t1 == 1.0 { b } else { fix(a + d * t1) },
        )
    })
}

/// Puts open land and the bottom of a `cut` below the fine sheet, on which even a
/// slight rise would cast a shadow.
fn sink(s: &mut Sheet, relief: Option<&Relief>, cut: &Lookup) {
    let side = TILE_SIZE as f32;
    let mut free: Vec<bool> = s
        .positions
        .iter()
        .map(|p| p.x > 0.0 && p.y > 0.0 && p.x < side && p.y < side)
        .collect();
    for t in &s.triangles {
        let open = match t.ground {
            Ground::Land(k) => k != Some(AreaKind::Water),
            _ => {
                let [a, b, c] = t.v.map(|i| s.positions[i as usize].truncate().as_dvec2());
                cut.contains((a + b + c) / 3.0)
            }
        };
        if !open {
            for i in t.v {
                free[i as usize] = false;
            }
        }
    }
    for (p, _) in s.positions.iter_mut().zip(free).filter(|(_, f)| *f) {
        let low = relief.map(|r| r.floor(p.truncate().as_dvec2(), 2) as f32);
        p.z = low.map_or(p.z, |z| z.min(p.z)) - SLACK as f32;
    }
}

/// Drops unused vertices.
fn compact(positions: Vec<Vec3>, mut triangles: Vec<Triangle>) -> Sheet {
    let mut map = vec![u32::MAX; positions.len()];
    let mut out = Vec::new();
    for t in &mut triangles {
        for i in &mut t.v {
            let m = &mut map[*i as usize];
            if *m == u32::MAX {
                *m = out.len() as u32;
                out.push(positions[*i as usize]);
            }
            *i = *m;
        }
    }
    Sheet {
        positions: out,
        triangles,
        ..Default::default()
    }
}

const _: () = assert!(CROSSWALK_WIDTH > 2.0 * RAMP_HALF);

/// Adds points where a triangle of pavement strays from the road's height, because
/// the triangle reaches a road at another height.  Where such roads meet, the
/// larger triangles make the smoother ride.
fn follow(cdt: &mut Mesh, field: &Field, street: &Lookup) {
    const ROUNDS: usize = 5;
    const SPAN: f64 = 0.6;
    const STRAY: f64 = 0.15;
    const SMALLEST: f64 = 0.1;
    let mut known: HashMap<usize, f64> = HashMap::new();
    for _ in 0..ROUNDS {
        let mut add = Vec::new();
        for f in cdt.inner_faces().filter(|f| f.area() > SMALLEST) {
            let v = f.vertices();
            let at = v.map(|v| DVec2::new(v.position().x, v.position().y));
            if !street.contains((at[0] + at[1] + at[2]) / 3.0) {
                continue;
            }
            let z: [f64; 3] = std::array::from_fn(|i| {
                let key = v[i].fix().index();
                *known.entry(key).or_insert_with(|| field.sample(at[i]).road)
            });
            let span = z.iter().fold(f64::MIN, |a, &b| a.max(b))
                - z.iter().fold(f64::MAX, |a, &b| a.min(b));
            if span < SPAN {
                continue;
            }
            // Splitting an edge between constraints would change the outline.
            let middle = |e: spade::handles::DirectedEdgeHandle<_, _, _, _>| {
                let [a, b] = e.vertices().map(|v| v.fix().index());
                let i = v.iter().position(|v| ![a, b].contains(&v.fix().index()))?;
                (!cdt.is_constraint_edge(e.as_undirected().fix()))
                    .then_some([(i + 1) % 3, (i + 2) % 3])
            };
            let edges = f.adjacent_edges().into_iter().filter_map(middle);
            let mids = edges.map(|[i, j]| ((at[i] + at[j]) / 2.0, (z[i] + z[j]) / 2.0));
            let center = ((at[0] + at[1] + at[2]) / 3.0, (z[0] + z[1] + z[2]) / 3.0);
            let stray = |&(p, z): &(DVec2, f64)| {
                let road = field.sample(p).road;
                (road - z).abs() > STRAY && field.undisturbed(p, road)
            };
            add.extend(mids.chain([center]).filter(stray).map(|(p, _)| p));
        }
        if add.is_empty() {
            break;
        }
        for p in add {
            let _ = cdt.insert(Point2::new(p.x, p.y));
        }
    }
}

/// Points across the pavement near an end.
fn mouth(r: &Ribbon, end: usize) -> impl Iterator<Item = DVec2> {
    let n = r.p.len();
    let (at, next) = [(0, 1), (n - 1, n - 2)][end];
    let (c, half) = (r.p[at], r.half[at] - 0.02);
    let along = (r.p[next] - c).normalize_or_zero();
    let steps = (half / 1.2).ceil() as i32;
    [-2.0, -1.0, 0.0, 1.5, 4.0]
        .into_iter()
        .filter(move |s| *s < r.p[next].distance(c))
        .flat_map(move |s| {
            (-steps..=steps)
                .map(move |i| c + along * s + along.perp() * half * f64::from(i) / f64::from(steps))
        })
}
