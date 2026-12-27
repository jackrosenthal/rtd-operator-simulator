//! Road markings, following the MUTCD and Denver's practice.

use std::cell::LazyCell;
use std::collections::HashMap;
use std::f64::consts::SQRT_2;
use std::sync::LazyLock;

use ::geo::{ConvexHull, MultiPoint};
use glam::{DVec2, Vec2};
use rtd_core::geo::project;
use rtd_core::world::*;
use rtd_core::{assets, geo};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::crosswalk::{CROSSWALK_WIDTH, Crosswalk, Stripes};
use rtd_world::surface::junction::{Arm, STOP_WIDTH};
use rtd_world::surface::ribbon::{
    self, Drift, Ribbon, VERGE, against, continuation, length, street, xy,
};
use rtd_world::surface::{Ground, SurfaceBuilder, Triangle};
use serde::Deserialize;

use crate::buildings::district::{District, district, in_boulder};
use crate::drape::{Corner, Drape};
use crate::kit::Color;
use crate::paint::GroundMaterials;
use crate::stations::{boulder, mccaslin};
use crate::{broadway, glyphs, ground, mall};

const LINE: f64 = 0.12;
const WIDE: f64 = 0.2;
/// Lines of a freeway, measured in aerials of US 36, I-25, and I-70.
const FAST: f64 = 0.15;
const DASH: f64 = 3.0;
const GAP: f64 = 9.0;
/// Length of the dots which lead through an intersection, and between them.
const DOT: f64 = 0.6;
const DOT_GAP: f64 = 1.3;
/// Green bars of a bike lane which cars cross.
const BAR: f64 = 0.6;
const BAR_GAP: f64 = 1.8;
/// Meters between the bars in a painted buffer beside a bike lane, measured on
/// Baseline Road in Boulder.
const BUFFER_BARS: f64 = 12.0;
/// Colored lanes lie below the lines.
const LIFT_LANE: f32 = 0.003;
const LIFT_LINE: f32 = 0.006;

/// Meters from a brick crosswalk to those on other legs.
const BRICK_REACH: f64 = 25.0;
/// Longest crosswalk over a lane for right turns, in meters.
const SLIP: f64 = 8.0;

/// What a junction asks of one end of an edge, in meters from the end.
#[derive(Clone, Copy, Debug, Default)]
struct End {
    /// Center and edge lines stay out of this stretch.
    clear: f64,
    /// Near edge of the stop line, for traffic that arrives here.
    stop: Option<f64>,
    /// The same where that line lies on the piece of road before this one, and
    /// so below 0.
    past: Option<f64>,
    signal: bool,
    /// Whether a signal nearby asks for the panels of a bus lane here.
    panels: bool,
    /// Centers of the panels "BUS" and "ONLY" for traffic which comes from the
    /// signal.
    after: [Option<f64>; 2],
    /// Lane lines turn solid within this distance.
    solid: f64,
    /// The crosswalk's near and far side.
    walk: Option<(f64, f64)>,
    /// The same crosswalk, which may lie at an angle.
    stripes: Option<Stripes>,
}

/// Length of a red panel, and between panels' centers.
const PANEL: f64 = 3.0;
const PANEL_PITCH: f64 = 5.2;
/// Length which the panels before a stop line need.
const PANEL_ROOM: f64 = PANEL_PITCH + PANEL / 2.0 + 1.0;

/// Junction details around a tile, shared by both levels of detail.
pub struct Plan {
    ends: HashMap<(EdgeIx, bool), End>,
    pub crosswalks: Vec<Crosswalk>,
    /// Nodes where people cross on brick.  The map may leave out the brick on
    /// other legs of the same intersection.
    bricks: Vec<DVec2>,
    pub edges: Vec<EdgeIx>,
    squares: Vec<Square>,
    platforms: Platforms,
    origin: DVec2,
}

/// Lines through the platforms beside bus lanes, in world meters.
struct Platforms(Vec<[DVec2; 2]>);

impl Platforms {
    fn new(g: &RoadGraph, edges: &[EdgeIx]) -> Self {
        let edges = edges.iter().map(|e| &g.edges[e.ix()]);
        let lines = edges.filter(|e| ribbon::platform(e).is_some());
        Self(
            lines
                .flat_map(|e| e.points.windows(2).map(|w| [xy(w[0]), xy(w[1])]))
                .collect(),
        )
    }

    /// Whether a platform closes the middle of the street at a point, so that
    /// nobody crosses there.
    fn close(&self, p: DVec2) -> bool {
        self.within(p, 0.0)
    }

    /// Whether a point lies beside a platform, or `past` meters from the end.
    fn within(&self, p: DVec2, past: f64) -> bool {
        const HALF_STREET: f64 = 14.0;
        self.0.iter().any(|[a, b]| {
            let d = *b - *a;
            let along = (p - *a).dot(d) / d.length_squared();
            let past = past / d.length().max(0.1);
            (-past..=1.0 + past).contains(&along) && (p - *a - d * along).length() < HALF_STREET
        })
    }
}

/// New asphalt where a rebuilt street meets others.
struct Square {
    /// One of the rebuilt roads, and the direction of that road.
    road: EdgeIx,
    along: DVec2,
    /// Counterclockwise, in tile coordinates.
    outline: Vec<DVec2>,
}

/// Meters out along the arm where the markings begin.
fn clear(a: &Arm) -> f64 {
    a.stop
        .map(|s| s + STOP_WIDTH)
        .or(a.crosswalk.map(|_| a.clear() + 0.6))
        .unwrap_or(a.trim)
}

impl Plan {
    pub fn new(b: &SurfaceBuilder, origin: DVec2) -> Self {
        let g = &*b.roads;
        let edges = b.edges_within(origin - 70.0, origin + 512.0 + 70.0);
        let mut js: Vec<JunctionIx> = edges
            .iter()
            .flat_map(|e| [g.edges[e.ix()].from, g.edges[e.ix()].to])
            .filter_map(|n| g.nodes[n.ix()].junction)
            .collect();
        js.sort();
        js.dedup();
        let signalized = |arms: &[Arm]| arms.iter().any(|a| a.control == Control::Signal);
        // New asphalt covers a junction from curb to curb, and stops in a
        // straight cut across the side streets.
        let square = |&j: &JunctionIx| {
            let arms = b.arms(j).iter();
            let arms: Vec<&Arm> = arms
                .filter(|a| rebuilt(&g.edges[a.chain[0].0.ix()]))
                .collect();
            let corners: MultiPoint = arms
                .iter()
                .flat_map(|a| {
                    let (p, t, half) = a.path.at(if a.breaks { clear(a) } else { 0.0 });
                    [-half, half].map(|h| p - origin + t.perp() * h)
                })
                .map(|p| (p.x, p.y))
                .collect();
            let hull = corners.convex_hull();
            let ring = hull.exterior().0.iter().skip(1);
            let outline: Vec<DVec2> = ring.map(|c| DVec2::new(c.x, c.y)).collect();
            (arms.len() > 1 && outline.len() > 2).then(|| Square {
                road: arms[0].chain[0].0,
                along: arms[0].path.at(0.0).1,
                outline,
            })
        };
        let squares = js.iter().filter_map(square).collect();
        let arms: Vec<(&Arm, bool)> = js
            .iter()
            .map(|&j| b.arms(j))
            .flat_map(|a| a.iter().map(|x| (x, signalized(a))))
            .collect();
        let platforms = Platforms::new(g, &edges);
        let mut ends: HashMap<(EdgeIx, bool), End> = HashMap::new();
        let mut crosswalks: Vec<Crosswalk> = js.iter().flat_map(|&j| b.crosswalks(j)).collect();
        for (a, signal) in arms {
            // Nobody crosses the middle of rebuilt Colfax without a signal or
            // beside a platform, so the lines run on past side streets.
            let on = (!signal || platforms.close(xy(g.nodes[a.node.ix()].pos)))
                && a.crosswalk.is_none()
                && a.stop.is_none()
                && rebuilt(&g.edges[a.chain[0].0.ix()]);
            if !a.breaks || on {
                continue;
            }
            let clear = clear(a);
            let mut base = 0.0;
            let mut panels = signal;
            let mut after = [clear + 3.5, clear + 3.5 + PANEL_PITCH].map(|s| signal.then_some(s));
            for &(e, outward) in &a.chain {
                let len = length(&g.edges[e.ix()]);
                let end = ends.entry((e, outward)).or_default();
                end.clear = end.clear.max(clear - base);
                end.signal |= signal && base == 0.0;
                // An edge which is too short leaves the panels to the next.
                end.panels |= panels;
                panels &= len - (clear - base).max(0.0) <= PANEL_ROOM;
                // Each panel lies on one edge.
                for (k, place) in end.after.iter_mut().enumerate() {
                    let Some(s) = after[k] else { continue };
                    let s = (s - base).max(PANEL / 2.0 + 0.2);
                    if s + PANEL / 2.0 > len {
                        break;
                    }
                    *place = Some(s);
                    after[k] = None;
                    after[1] = after[1].map(|x| x.max(base + s + PANEL_PITCH));
                }
                end.walk = a.crosswalk.map(|c| {
                    let half = a.clear() + 0.3 - c.at;
                    (c.at - half - base, c.at + half - base)
                });
                end.stripes = a.stripes(outward, base);
                match a.stop {
                    Some(s) if s < base => end.past = Some(s - base),
                    Some(s) if s < base + len => end.stop = Some(s - base),
                    _ => {}
                }
                if a.stop.is_some() {
                    end.solid = end.solid.max(clear + 28.0 - base);
                }
                base += len;
                if base > clear + 30.0 {
                    break;
                }
            }
        }
        for &e in edges.iter().filter(|&&e| offset(g, &platforms, e)) {
            let ends_of = [(g.edges[e.ix()].from, true), (g.edges[e.ix()].to, false)];
            let open = |n: NodeIx| !through(g, n) && !platforms.close(xy(g.nodes[n.ix()].pos));
            for (_, at_from) in ends_of.into_iter().filter(|&(n, _)| open(n)) {
                ends.entry((e, at_from)).or_default().clear = LEG;
            }
        }
        let mut nodes: Vec<NodeIx> = edges
            .iter()
            .flat_map(|e| [g.edges[e.ix()].from, g.edges[e.ix()].to])
            .collect();
        nodes.sort();
        nodes.dedup();
        for n in nodes {
            let Some(c) = b.midblock(n) else { continue };
            crosswalks.push(c);
            for &e in &g.nodes[n.ix()].edges {
                let r = &g.edges[e.ix()];
                for at_from in [true, false] {
                    if street(r.class) && if at_from { r.from } else { r.to } == n {
                        let k = ends.entry((e, at_from)).or_default();
                        k.clear = k.clear.max(CROSSWALK_WIDTH / 2.0 + 0.6);
                        k.stripes = Some(Stripes {
                            at: 0.0,
                            slope: 0.0,
                        });
                        let stops = r.traced.as_ref().map(|t| t.stop());
                        if let Some(s) = stops.and_then(|s| s[usize::from(!at_from)]) {
                            k.stop = Some(s - STOP_WIDTH / 2.0);
                            k.clear = k.clear.max(s + STOP_WIDTH / 2.0);
                        }
                    }
                }
            }
        }
        let paved = |e: &EdgeIx| {
            let e = &g.edges[e.ix()];
            e.class == RoadClass::Footway && e.surface == Surface::Pavers
        };
        let mut bricks: Vec<DVec2> = edges
            .iter()
            .filter(|e| street(g.edges[e.ix()].class))
            .flat_map(|e| [g.edges[e.ix()].from, g.edges[e.ix()].to])
            .map(|n| &g.nodes[n.ix()])
            .filter(|n| n.crosswalk && n.edges.iter().any(paved))
            .map(|n| xy(n.pos) - origin)
            .collect();
        bricks.dedup();
        Self {
            ends,
            crosswalks,
            bricks,
            edges,
            squares,
            platforms,
            origin,
        }
    }

    /// Whether new asphalt covers this place in a junction.
    pub fn renewed(&self, p: DVec2) -> bool {
        self.squares.iter().any(|s| {
            let next = s.outline.iter().cycle().skip(1);
            let mut sides = s.outline.iter().zip(next);
            sides.all(|(&a, &b)| (b - a).perp_dot(p - a) >= 0.0)
        })
    }

    /// Meters at the start and the end of an edge which junctions take.
    pub fn taken(&self, e: EdgeIx) -> [f64; 2] {
        [true, false].map(|at_from| self.end(e, at_from).clear)
    }

    /// Meters from an end of an edge to where the lines begin, past the stop
    /// line and the crosswalk.
    pub fn clear(&self, e: EdgeIx, at_from: bool) -> f64 {
        self.end(e, at_from).clear
    }

    fn end(&self, e: EdgeIx, at_from: bool) -> End {
        self.ends.get(&(e, at_from)).copied().unwrap_or_default()
    }
}

/// Meters from the middle of a cross street to the lines beyond.
const LEG: f64 = 8.0;

fn signaled(g: &RoadGraph, e: &RoadEdge) -> bool {
    let junction = g.nodes[e.from.ix()].junction;
    junction.is_some_and(|j| g.junctions[j.ix()].control == Control::Signal)
}

/// Whether an edge only runs on as another at a node.
fn through(g: &RoadGraph, n: NodeIx) -> bool {
    let n = &g.nodes[n.ix()];
    n.edges.len() == 2 && !n.crosswalk
}

/// Whether an edge of rebuilt Colfax, inside one intersection, is on the way
/// from one leg of a cross street to another beside a platform, as at Madison.
/// The photo which shows the lines there leaves the last meters before the open
/// leg unconfirmed.
fn offset(g: &RoadGraph, platforms: &Platforms, ix: EdgeIx) -> bool {
    let e = &g.edges[ix.ix()];
    let junction = |n: NodeIx| g.nodes[n.ix()].junction;
    let inside = junction(e.from);
    if inside.is_none() || inside != junction(e.to) || !signaled(g, e) || !rebuilt(e) {
        return false;
    }
    [e.from, e.to].into_iter().any(|mut node| {
        let mut at = ix;
        while through(g, node) {
            let edges = &g.nodes[node.ix()].edges;
            let Some(&next) = edges.iter().find(|&&o| o != at) else {
                return false;
            };
            let o = &g.edges[next.ix()];
            node = if o.from == node { o.to } else { o.from };
            if junction(node) != inside || next == ix {
                return false;
            }
            at = next;
        }
        platforms.close(xy(g.nodes[node.ix()].pos))
    })
}

pub struct Painter<'a> {
    pub drape: &'a Drape<'a>,
    pub out: &'a mut MeshData,
}

/// Gutters stay bare concrete.
fn resurfaced(t: &Triangle) -> bool {
    paved(t) && t.ground != Ground::Gutter
}

pub fn paved(t: &Triangle) -> bool {
    matches!(
        t.ground,
        Ground::Road(_) | Ground::Gutter | Ground::BusPad | Ground::TrackSlab
    )
}

impl Painter<'_> {
    pub fn polygon(&mut self, m: MaterialId, p: &[DVec2], lift: f32) {
        self.mapped(m, p, lift, &|p| p, paved);
    }

    /// Polygon of road paint which tires have worn by a share from 0 to 1.
    fn worn(&mut self, m: MaterialId, p: &[DVec2], lift: f32, wear: f64) {
        let mut q: Vec<Vec2> = p.iter().map(|p| p.as_vec2()).collect();
        glyphs::orient(&mut q);
        // Tires leave rubber as they wear the paint, and `material.wgsl` reads
        // the wear from the color.
        let gray = 1.0 - 0.3 * wear as f32;
        let color = [gray, gray, gray, 1.0];
        let c: Vec<Corner> = q.iter().map(|&p| Corner::new(p, p, color)).collect();
        self.drape.polygon(self.out, m, &c, lift, paved);
    }

    /// Convex polygon of colored paving on what curbs surround.
    fn island(&mut self, m: MaterialId, p: &[DVec2], color: Color) {
        let mut q: Vec<Vec2> = p.iter().map(|p| p.as_vec2()).collect();
        glyphs::orient(&mut q);
        let c: Vec<Corner> = q
            .iter()
            .map(|&p| Corner::new(p, p, color.map(|v| f32::from(v) / 255.0)))
            .collect();
        let raised = |t: &Triangle| {
            matches!(
                t.ground,
                Ground::Land(_)
                    | Ground::Shoulder
                    | Ground::Median { .. }
                    | Ground::Sidewalk
                    | Ground::Path
            )
        };
        self.drape.polygon(self.out, m, &c, LIFT_LANE, raised);
    }

    /// Polygon on the ground which `on` picks, with the texture coordinates
    /// which `uv` finds for a corner.
    fn mapped(
        &mut self,
        m: MaterialId,
        p: &[DVec2],
        lift: f32,
        uv: &dyn Fn(Vec2) -> Vec2,
        on: fn(&Triangle) -> bool,
    ) {
        let mut q: Vec<Vec2> = p.iter().map(|p| p.as_vec2()).collect();
        glyphs::orient(&mut q);
        let c: Vec<Corner> = q.iter().map(|&p| Corner::new(p, uv(p), [1.0; 4])).collect();
        self.drape.polygon(self.out, m, &c, lift, on);
    }

    /// Band between two lateral offsets along a ribbon, both to the right of
    /// the centerline.
    fn band(
        &mut self,
        m: MaterialId,
        r: &Ribbon,
        s: (f64, f64),
        offset: impl Fn(f64) -> (f64, f64),
        lift: f32,
    ) {
        self.mapped_band(m, r, s, offset, lift, &|p| p, paved);
    }

    #[allow(clippy::too_many_arguments)]
    fn mapped_band(
        &mut self,
        m: MaterialId,
        r: &Ribbon,
        s: (f64, f64),
        offset: impl Fn(f64) -> (f64, f64),
        lift: f32,
        uv: &dyn Fn(Vec2) -> Vec2,
        on: fn(&Triangle) -> bool,
    ) {
        if s.1 - s.0 < 0.05 {
            return;
        }
        let mut cuts = vec![s.0];
        cuts.extend(
            r.s.iter()
                .copied()
                .filter(|&x| x > s.0 + 0.3 && x < s.1 - 0.3),
        );
        cuts.push(s.1);
        let at = |x: f64| {
            let i = r.s.partition_point(|&v| v <= x).clamp(1, r.s.len() - 1);
            let t = (x - r.s[i - 1]) / (r.s[i] - r.s[i - 1]).max(1e-6);
            let n = r.n[i - 1].lerp(r.n[i], t).normalize_or(r.n[i]);
            let (a, b) = offset(x);
            let p = r.p[i - 1].lerp(r.p[i], t);
            (p - n * a, p - n * b)
        };
        let mut prev = at(cuts[0]);
        for &x in &cuts[1..] {
            let next = at(x);
            self.mapped(m, &[prev.0, prev.1, next.1, next.0], lift, uv, on);
            prev = next;
        }
    }

    /// Shapes from [`glyphs`], placed at `p` facing `forward`.
    fn stamp(&mut self, m: MaterialId, shapes: &[Vec<Vec2>], p: DVec2, forward: DVec2) {
        let right = -forward.perp();
        for s in shapes {
            let q: Vec<DVec2> = s
                .iter()
                .map(|v| p + right * v.x as f64 + forward * v.y as f64)
                .collect();
            self.polygon(m, &q, LIFT_LINE);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    None,
    Solid,
    Broken,
    /// Solid near junctions, else broken.
    Lane,
    Wide,
    /// Two wide lines beside a bus lane in the middle of the street.
    DoubleWide,
    DoubleSolid,
    /// Solid to the left, and broken to the right, along the points.
    SolidBroken,
    BrokenSolid,
    /// T marks between parked cars, where [`painted`] has them.
    Stalls,
    Dots,
}

/// A row of T marks, from the first to the last, in latitude and longitude.
#[derive(Deserialize)]
struct Row {
    from: [f64; 2],
    to: [f64; 2],
}

#[derive(Deserialize)]
struct RowsFile {
    row: Vec<Row>,
}

static ROWS: LazyLock<Vec<[DVec2; 2]>> = LazyLock::new(|| {
    let file: RowsFile = assets::load("network/stall-marks.toml").expect("rows of stalls");
    let ends = |r: &Row| [r.from, r.to].map(|p| geo::project(p[0], p[1]));
    file.row.iter().map(ends).collect()
});

/// Whether the stalls beside a parking lane have marks at a point of its edge.
fn marked(p: DVec2) -> bool {
    /// Meters between the marks and the edge of the lane on the map.
    const ASIDE: f64 = 3.0;
    ROWS.iter().any(|[a, b]| {
        let d = *b - *a;
        let f = ((p - *a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        (*a + d * f).distance_squared(p) < ASIDE * ASIDE
    })
}

fn travel(k: LaneKind) -> bool {
    matches!(k, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Whether paint tells bus lanes apart.  Busways and bus ramps have signs.
fn painted(e: &RoadEdge) -> bool {
    e.class != RoadClass::Busway && !e.link
}

/// Whether a bus lane is for left turns only.
fn turning_bus(l: &Lane) -> bool {
    l.kind == LaneKind::Bus && l.arrows() == TURN_LEFT
}

/// Whether a bus lane runs in the middle of the street, with other traffic to
/// its right.
pub fn middle_bus(e: &RoadEdge, i: usize) -> bool {
    let l = &e.lanes[i];
    if turning_bus(l) {
        return false;
    }
    let right = |by: usize| {
        let k = if l.forward {
            i.checked_add(by)
        } else {
            i.checked_sub(by)
        };
        k.and_then(|k| e.lanes.get(k)).map(|r| r.kind)
    };
    l.kind == LaneKind::Bus
        && e.class != RoadClass::Busway
        && match right(1) {
            Some(LaneKind::Drive | LaneKind::CenterTurn) => true,
            // A platform, unless a bike lane passes behind.
            Some(LaneKind::Median) => right(2) != Some(LaneKind::Bike),
            // The strip before and past the platform.
            Some(LaneKind::Shoulder) => right(2) == Some(LaneKind::Drive),
            _ => false,
        }
}

fn has_middle_bus(e: &RoadEdge) -> bool {
    (0..e.lanes.len()).any(|i| middle_bus(e, i))
}

/// Whether the street was repaved for center bus lanes in 2026.  Includes the
/// places on the open part of Colfax where the bus lane leaves the middle.
pub fn rebuilt(e: &RoadEdge) -> bool {
    // Broadway, and Albion Street behind the station at Colorado Boulevard;
    // see docs/research/east-colfax.md.
    const COLFAX: [(f64, f64); 2] = [(39.74008, -104.98740), (39.74013, -104.93952)];
    let on_colfax = || {
        let [a, b] = COLFAX.map(|(lat, lon)| project(lat, lon));
        let along = (b - a).normalize();
        let [p, q] = [e.points[0], e.points[e.points.len() - 1]].map(xy);
        let mid = (p + q) / 2.0 - a;
        (0.0..a.distance(b)).contains(&mid.dot(along))
            && mid.perp_dot(along).abs() < 25.0
            && (q - p).normalize_or_zero().dot(along).abs() > 0.9
    };
    has_middle_bus(e) || e.class == RoadClass::Primary && on_colfax()
}

/// Whether lane `i` or the next is an island that parts a bike lane from
/// traffic.
fn beside_bikes(e: &RoadEdge, i: usize) -> bool {
    [i, i + 1].into_iter().any(|k| {
        let near = [k.wrapping_sub(1), k + 1].map(|j| e.lanes.get(j));
        e.lanes[k].kind == LaneKind::Median
            && near.into_iter().flatten().any(|l| l.kind == LaneKind::Bike)
    })
}

/// Whether photos show that lane `i` is a painted buffer between traffic and a
/// bike lane.
fn bike_buffer(e: &RoadEdge, i: usize) -> bool {
    let next = |j: usize| e.lanes.get(j).filter(|l| l.forward == e.lanes[i].forward);
    let kinds = [i.wrapping_sub(1), i + 1].map(|j| next(j).map(|l| l.kind));
    e.traced.is_some()
        && e.lanes[i].kind == LaneKind::Shoulder
        && kinds.contains(&Some(LaneKind::Bike))
        && kinds.into_iter().flatten().any(travel)
}

/// Paint on a traced border.
fn traced(e: &RoadEdge, t: &Traced, border: usize) -> (Style, bool) {
    match t.paint[border] {
        Paint::None | Paint::Curb => (Style::None, false),
        Paint::Dash => (Style::Broken, false),
        Paint::Dots => (Style::Dots, false),
        Paint::Solid => (Style::Solid, false),
        Paint::Wide => (Style::Wide, false),
        Paint::Yellow => (Style::Solid, true),
        Paint::YellowDash => (Style::Broken, true),
        Paint::YellowTurn
            if e.lanes
                .get(border)
                .is_some_and(|l| l.kind == LaneKind::CenterTurn) =>
        {
            (Style::SolidBroken, true)
        }
        Paint::YellowTurn => (Style::BrokenSolid, true),
        Paint::DoubleYellow => (Style::DoubleSolid, true),
    }
}

/// Line between two neighboring lanes, and whether the line is yellow.
fn between(e: &RoadEdge, i: usize) -> (Style, bool) {
    use LaneKind::*;
    if let Some(t) = &e.traced {
        return traced(e, t, i + 1);
    }
    let (l, r) = (&e.lanes[i], &e.lanes[i + 1]);
    let quiet = e.class >= RoadClass::Residential;
    match (l.kind, r.kind) {
        // A painted median, and a buffer beside lanes which run the same way.
        (Shoulder, _) if i > 0 && e.lanes[i - 1].forward != r.forward => (Style::DoubleSolid, true),
        (_, Shoulder) if i + 2 < e.lanes.len() && e.lanes[i + 2].forward != l.forward => {
            (Style::DoubleSolid, true)
        }
        (Shoulder, _) if i > 0 => (Style::Solid, false),
        (_, Shoulder) if i + 2 < e.lanes.len() => (Style::Solid, false),
        (Shoulder, k) | (k, Shoulder) if k != Shoulder => {
            // The left edge of a one-way roadway is yellow.
            let left = l.kind == Shoulder;
            (Style::Solid, left == r.forward && l.forward == r.forward)
        }
        (Median, _) | (_, Median) if beside_bikes(e, i) => (Style::None, false),
        (Median, _) | (_, Median) => (Style::Solid, true),
        (CenterTurn, _) => (Style::BrokenSolid, true),
        (_, CenterTurn) => (Style::SolidBroken, true),
        // Reversible, so both lanes run the same way at any time.
        (Express, Express) => (Style::Lane, false),
        _ if l.forward != r.forward => {
            if quiet && e.lanes.iter().filter(|l| travel(l.kind)).count() <= 2 {
                (Style::None, true)
            } else {
                (Style::DoubleSolid, true)
            }
        }
        (Bike, Parking) | (Parking, Bike) => (Style::Solid, false),
        (Bike, _) | (_, Bike) => (Style::Solid, false),
        (Parking, _) | (_, Parking) => (Style::Stalls, false),
        (Bus, Bus) => (Style::Broken, false),
        (Bus, _) | (_, Bus) if middle_bus(e, i) || middle_bus(e, i + 1) => {
            (Style::DoubleWide, false)
        }
        (Bus, _) | (_, Bus) => (Style::Wide, false),
        _ => (Style::Lane, false),
    }
}

/// Whether an express lane runs just left of a freeway, past painted lines.
fn beside_express(b: &SurfaceBuilder, ix: EdgeIx) -> bool {
    let express = |e: &RoadEdge| e.lanes.iter().any(|l| l.kind == LaneKind::Express);
    // Meters right of the centerline to the edges of the traffic lanes.
    let reach = |e: &RoadEdge| {
        let lanes = || (0..e.lanes.len()).filter(|&i| travel(e.lanes[i].kind));
        let half = |i: usize| e.lanes[i].width / 2.0;
        let (a, z) = (lanes().next()?, lanes().next_back()?);
        let ends = (e.lane_offset(a) - half(a), e.lane_offset(z) + half(z));
        Some((f64::from(ends.0), f64::from(ends.1)))
    };
    let e = &b.roads.edges[ix.ix()];
    if e.class != RoadClass::Motorway || express(e) || !e.lanes.iter().all(|l| l.forward) {
        return false;
    }
    let k = e.points.len() / 2;
    let (p, q) = (xy(e.points[k - 1]), xy(e.points[k]));
    let (p, dir) = ((p + q) / 2.0, (q - p).normalize_or_zero());
    let Some((left, _)) = reach(e) else {
        return false;
    };
    let around = b.edges_within(p - 12.0, p + 12.0);
    around.iter().map(|o| &b.roads.edges[o.ix()]).any(|o| {
        express(o)
            && o.points.windows(2).any(|w| {
                let (a, z) = (xy(w[0]), xy(w[1]));
                let along = (z - a).normalize_or_zero();
                let s = (p - a).dot(along);
                let Some((_, right)) = reach(o).filter(|_| along.dot(dir) > 0.97) else {
                    return false;
                };
                let gap = (p - a).perp_dot(along) + left - right;
                (0.0..=(z - a).length()).contains(&s) && gap.abs() < 2.5
            })
    })
}

/// Curves a freeway or a ramp at the map's points, where the lines would show a
/// corner.
pub(crate) fn rounded(r: Ribbon, e: &RoadEdge) -> Ribbon {
    /// Farthest from the point that a curve begins, and that the middle strays.
    const REACH: f64 = 14.0;
    const STRAY: f64 = 0.35;
    const PIECES: usize = 6;
    if e.class != RoadClass::Motorway && !e.link {
        return r;
    }
    let mut out = Ribbon {
        p: Vec::new(),
        z: Vec::new(),
        s: Vec::new(),
        n: Vec::new(),
        half: Vec::new(),
        aside: Vec::new(),
        bank: Vec::new(),
        trench: Vec::new(),
        ..r.clone()
    };
    let last = r.p.len() - 1;
    for i in 0..=last {
        let mut push = |p: DVec2, n: DVec2, s: f64| {
            out.p.push(p);
            out.n.push(n);
            out.s.push(s);
            out.z.push(r.z[i]);
            out.half.push(r.half[i]);
            out.aside.push(r.aside[i]);
            out.bank.push(r.bank[i]);
            out.trench.push(r.trench[i]);
        };
        if i == 0 || i == last {
            push(r.p[i], r.n[i], r.s[i]);
            continue;
        }
        let (back, on) = (r.p[i - 1] - r.p[i], r.p[i + 1] - r.p[i]);
        let turn = (-back).angle_to(on).abs();
        let reach = (back.length().min(on.length()) / 2.0)
            .min(REACH)
            .min(2.0 * STRAY / (turn / 2.0).tan().max(1e-6));
        if turn < 0.004 || reach < 0.5 {
            push(r.p[i], r.n[i], r.s[i]);
            continue;
        }
        let (back, on) = (back.normalize_or_zero(), on.normalize_or_zero());
        for k in 0..=PIECES {
            let t = k as f64 / PIECES as f64;
            let p = r.p[i] + reach * (back * (1.0 - t).powi(2) + on * t * t);
            let along = (on * t - back * (1.0 - t)).normalize_or(on);
            push(p, along.perp(), r.s[i] + reach * (2.0 * t - 1.0));
        }
    }
    out
}

/// Another roadway of the same freeway, or a ramp.
struct Beside {
    r: Ribbon,
    drift: Drift,
    /// The outer traffic lanes.
    lanes: (usize, usize),
    e: EdgeIx,
    /// Lines this many meters inside the edge of a lane end there.
    inside: f64,
}

impl Beside {
    fn new(b: &SurfaceBuilder, e: EdgeIx, origin: DVec2) -> Option<Self> {
        let lanes = &b.roads.edges[e.ix()].lanes;
        let first = lanes.iter().position(|l| travel(l.kind))?;
        let last = lanes.iter().rposition(|l| travel(l.kind))?;
        let drift = b.drift(e);
        Some(Self {
            r: Ribbon::new(&b.roads, e, origin, &drift, |_| false),
            drift,
            lanes: (first, last),
            e,
            inside: INSIDE,
        })
    }
}

/// Roadways which may share pavement with a freeway or a ramp, and the ramps at
/// both ends of a one-way street.
fn beside(b: &SurfaceBuilder, ix: EdgeIx, origin: DVec2) -> Vec<Beside> {
    let g = &*b.roads;
    let fast = |e: &RoadEdge| e.class == RoadClass::Motorway || e.link;
    let e = &g.edges[ix.ix()];
    let one_way = |e: &RoadEdge| street(e.class) && e.lanes.iter().all(|l| l.forward);
    // A ramp and a street which meet.
    let meet = |o: EdgeIx| {
        let other = &g.edges[o.ix()];
        o != ix && fast(other) != fast(e) && one_way(e) && one_way(other)
    };
    let mut near: Vec<EdgeIx> = [e.from, e.to]
        .into_iter()
        .flat_map(|n| g.nodes[n.ix()].edges.iter().copied())
        .filter(|&o| meet(o) && b.part(o) == b.part(ix))
        .collect();
    near.dedup();
    let mut out: Vec<Beside> = near
        .into_iter()
        .filter_map(|o| Beside::new(b, o, origin))
        .map(|o| Beside { inside: MEET, ..o })
        .collect();
    if !fast(e) {
        return out;
    }
    let ends = || e.points.iter().map(|p| xy(*p));
    let lo = ends().reduce(DVec2::min).unwrap_or_default() - 15.0;
    let hi = ends().reduce(DVec2::max).unwrap_or_default() + 15.0;
    let around = b.edges_within(lo, hi).into_iter();
    out.extend(
        around
            .filter(|&o| o != ix && fast(&g.edges[o.ix()]) && b.part(o) == b.part(ix))
            .filter_map(|o| Beside::new(b, o, origin)),
    );
    out
}

/// Meters below which a link is a turn lane past an island, rather than a ramp.
const TURN_LANE: f64 = 150.0;

/// Whether a link runs past an island at an intersection.  Of the branches of a
/// ramp, the leftmost is the ramp itself.
pub fn turn_lane(g: &RoadGraph, ix: EdgeIx) -> bool {
    let link = |e: EdgeIx| {
        let e = &g.edges[e.ix()];
        e.link && street(e.class) && e.lanes.iter().all(|l| l.forward == e.lanes[0].forward)
    };
    if !link(ix) {
        return false;
    }
    let mut len = length(&g.edges[ix.ix()]);
    let (mut ramp, mut right) = (false, false);
    for mut node in [g.edges[ix.ix()].from, g.edges[ix.ix()].to] {
        let mut at = ix;
        while len < TURN_LANE
            && let Some(next) = continuation(g, at, node).filter(|&n| n != ix && link(n))
        {
            let e = &g.edges[next.ix()];
            len += length(e);
            node = if e.from == node { e.to } else { e.from };
            at = next;
        }
        let leaves = |e: EdgeIx| g.edges[e.ix()].from == node;
        let way = |e: EdgeIx| {
            let points = &g.edges[e.ix()].points;
            let last = points.len() - 1;
            let point = |i: usize| xy(points[if leaves(e) { i } else { last - i }]);
            let far = (1..last).find(|&i| point(i).distance(point(0)) > 10.0);
            point(far.unwrap_or(last)) - point(0)
        };
        let others = || {
            let edges = g.nodes[node.ix()].edges.iter().copied();
            edges.filter(|&o| o != at && street(g.edges[o.ix()].class))
        };
        let streets = others().map(|o| &g.edges[o.ix()]).filter(|e| !e.link);
        let [mut meets, mut freeway] = [false; 2];
        for e in streets {
            meets = true;
            freeway |= e.class == RoadClass::Motorway;
        }
        if freeway {
            return false;
        }
        if meets {
            continue;
        }
        for o in others() {
            ramp = true;
            if leaves(o) == leaves(at) {
                let left = way(at).perp_dot(way(o));
                right |= if leaves(at) { left > 0.0 } else { left < 0.0 };
            }
        }
    }
    len < TURN_LANE && (right || !ramp)
}

/// A street whose pavement a link shares.
struct Joined<'a> {
    r: Ribbon,
    drift: Drift,
    e: &'a RoadEdge,
}

fn joined<'a>(b: &'a SurfaceBuilder, r: &Ribbon, origin: DVec2) -> Vec<Joined<'a>> {
    let g = &*b.roads;
    let ix = EdgeIx(r.edge);
    if !g.edges[ix.ix()].link {
        return Vec::new();
    }
    let lo = r.p.iter().copied().reduce(DVec2::min).unwrap_or_default() - 20.0;
    let hi = r.p.iter().copied().reduce(DVec2::max).unwrap_or_default() + 20.0;
    b.edges_within(lo + origin, hi + origin)
        .into_iter()
        .filter(|&o| {
            let e = &g.edges[o.ix()];
            let joins = street(e.class) && !e.link && e.class != RoadClass::Motorway;
            joins && b.part(o) == b.part(ix)
        })
        .map(|o| {
            let drift = b.drift(o);
            Joined {
                r: Ribbon::new(g, o, origin, &drift, |_| false),
                drift,
                e: &g.edges[o.ix()],
            }
        })
        .collect()
}

impl Joined<'_> {
    fn covers(&self, p: DVec2) -> bool {
        // Past the ends, where the next edge of a bent street begins.
        const PAST: f64 = 1.0;
        (1..self.r.p.len()).any(|k| {
            let (a, z) = (self.r.p[k - 1], self.r.p[k]);
            let along = (z - a).normalize_or_zero();
            let s = (p - a).dot(along);
            let len = a.distance(z);
            let reach = self
                .drift
                .reach(self.e, self.r.s[k - 1] + s.clamp(0.0, len));
            let right = (p - a).perp_dot(along);
            (-PAST..=len + PAST).contains(&s) && right.abs() < reach[usize::from(right > 0.0)]
        })
    }
}

/// Meters between a road and a ramp where the nose of the gore stands.
const GORE: f64 = 4.0;
/// Lines this close to the edge of a lane are the edge line.
const INSIDE: f64 = 0.3;
/// The same where a ramp leaves a street, whose lines meet in a point.
const MEET: f64 = 0.1;

impl Beside {
    /// Edges of the traffic lanes which run along `dir` beside `p`, in meters
    /// to the right.
    fn reach(&self, g: &RoadGraph, p: DVec2, dir: DVec2) -> Option<(f64, f64)> {
        self.across(g, p, |along| along.dot(dir) >= 0.9)
    }

    /// The same where the roadway runs a way which `fits`.
    fn across(&self, g: &RoadGraph, p: DVec2, fits: impl Fn(DVec2) -> bool) -> Option<(f64, f64)> {
        let e = &g.edges[self.e.ix()];
        (1..self.r.p.len()).find_map(|k| {
            let (a, z) = (self.r.p[k - 1], self.r.p[k]);
            let along = (z - a).normalize_or_zero();
            let s = (p - a).dot(along);
            if !fits(along) || !(0.0..=a.distance(z)).contains(&s) {
                return None;
            }
            let right = (p - a).perp_dot(along);
            let edge = |i: usize, side: f64| {
                f64::from(e.lane_offset(i))
                    + self.drift.lane(i, self.r.s[k - 1] + s)
                    + side * f64::from(e.lanes[i].width) / 2.0
                    - right
            };
            Some((edge(self.lanes.0, -1.0), edge(self.lanes.1, 1.0)))
        })
    }

    /// Whether `p` lies on a traffic lane which runs along `dir`.
    fn covers(&self, g: &RoadGraph, p: DVec2, dir: DVec2) -> bool {
        self.reach(g, p, dir)
            .is_some_and(|(left, right)| left <= -self.inside && right > self.inside)
    }

    /// Whether `p` is within some meters of the traffic lanes which run along
    /// `dir`.
    fn near(&self, g: &RoadGraph, p: DVec2, dir: DVec2, meters: f64) -> bool {
        self.reach(g, p, dir)
            .is_some_and(|(left, right)| left < meters && right > -meters)
    }

    /// Whether `p` lies on a traffic lane.
    fn holds(&self, g: &RoadGraph, p: DVec2) -> bool {
        self.across(g, p, |_| true)
            .is_some_and(|(left, right)| left < 0.0 && right > 0.0)
    }

    /// Whether an express lane lies to the left of `p`.
    fn express(&self, g: &RoadGraph, p: DVec2, dir: DVec2) -> bool {
        let lanes = &g.edges[self.e.ix()].lanes;
        lanes.iter().any(|l| l.kind == LaneKind::Express)
            && self.reach(g, p, dir).is_some_and(|r| r.0 <= -INSIDE)
    }
}

/// Stretches where the edge line of a freeway or a ramp is not on another
/// roadway's lanes.
fn open(
    g: &RoadGraph,
    others: &[Beside],
    r: &Ribbon,
    span: (f64, f64),
    offset: impl Fn(f64) -> f64,
) -> Vec<(f64, f64)> {
    if others.is_empty() {
        return vec![span];
    }
    let step = if others.iter().any(|o| o.inside < INSIDE) {
        0.5
    } else {
        2.0
    };
    stretches(r, span, step, offset, |p, dir| {
        others.iter().any(|o| o.covers(g, p, dir))
    })
}

/// Stretches of a line where `covered` does not hold, given a point on the
/// line and the direction.
fn except(
    r: &Ribbon,
    span: (f64, f64),
    offset: impl Fn(f64) -> f64,
    covered: impl Fn(DVec2, DVec2) -> bool,
) -> Vec<(f64, f64)> {
    stretches(r, span, 2.0, offset, covered)
}

fn stretches(
    r: &Ribbon,
    span: (f64, f64),
    step: f64,
    offset: impl Fn(f64) -> f64,
    covered: impl Fn(DVec2, DVec2) -> bool,
) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let count = ((span.1 - span.0) / step).ceil().max(1.0) as usize;
    let step = (span.1 - span.0) / count as f64;
    for k in 0..count {
        let s = span.0 + k as f64 * step;
        let x = s + step / 2.0;
        let i = r.s.partition_point(|&v| v <= x).clamp(1, r.s.len() - 1);
        let dir = (r.p[i] - r.p[i - 1]).normalize_or_zero();
        let p = r.p[i - 1] + dir * (x - r.s[i - 1]) - dir.perp() * offset(x);
        if covered(p, dir) {
            continue;
        }
        match out.last_mut() {
            Some(l) if (l.1 - s).abs() < 1e-6 => l.1 = s + step,
            _ => out.push((s, s + step)),
        }
    }
    out
}

/// Paints the streets on one sheet.  Without `full`, only the marks that show
/// from afar.
pub fn paint(
    painter: &mut Painter,
    b: &SurfaceBuilder,
    plan: &Plan,
    part: u32,
    full: bool,
    m: &GroundMaterials,
) {
    let g = &*b.roads;
    for &ix in &plan.edges {
        let e = &g.edges[ix.ix()];
        let (from, to) = (&g.nodes[e.from.ix()], &g.nodes[e.to.ix()]);
        let inner = from.junction.is_some() && from.junction == to.junction;
        let crossed = || [e.from, e.to].iter().any(|&n| against(g, ix, n).is_some());
        let on = || rebuilt(e) && (!signaled(g, e) || offset(g, &plan.platforms, ix));
        let shown = || e.traced.is_some() && !rebuilt(e);
        let marked = street(e.class)
            && (!inner || crossed() || on() || shown())
            && matches!(e.surface, Surface::Asphalt | Surface::Concrete)
            && b.part(ix) == part;
        if marked {
            let drift = b.drift(ix);
            let r = rounded(Ribbon::new(g, ix, plan.origin, &drift, |_| false), e);
            edge(painter, b, ix, &r, &drift, plan, full, m);
        }
    }
    for q in plan.squares.iter().filter(|q| b.part(q.road) == part) {
        // One lane without paths of tires, which cross in every direction here.
        let uv = |_: Vec2| Vec2::new(1.05, 0.0);
        painter.mapped(m.fresh, &q.outline, LIFT_LANE / 2.0, &uv, resurfaced);
        // Tar seals the cuts across the side streets.
        const TAR: f64 = 0.07;
        let next = q.outline.iter().cycle().skip(1);
        for (&a, &z) in q.outline.iter().zip(next) {
            let d = (z - a).normalize_or_zero();
            if d.dot(q.along).abs() > 0.7 {
                let out = -d.perp() * TAR;
                painter.polygon(m.sealant, &[a, z, z + out, a + out], LIFT_LANE / 2.0);
            }
        }
    }
    if part == 0 {
        for c in &plan.crosswalks {
            if boulder::special_crosswalk(c.middle()) {
                continue;
            }
            if mall::rebuilt(c.middle()) {
                // Bars lead over the cross streets, but not over the busway.
                if !mall::follows(c.along) {
                    crosswalk(painter, b, c, plan.origin, full, m);
                }
                continue;
            }
            let p = c.middle() - plan.origin;
            if crate::props::grounds::crossing(c.ends) {
                continue;
            }
            if mccaslin::brick(c.middle()) {
                brick_crosswalk(painter, c, plan.origin, [m.brick, m.white]);
            } else if broadway::covers(c.middle()) {
                if c.ends[0].distance(c.ends[1]) < SLIP {
                    let side = c.along * (CROSSWALK_WIDTH / 2.0);
                    let [a, z] = c.ends.map(|p| p - plan.origin);
                    let q = [a - side, a + side, z + side, z - side];
                    painter.polygon(m.brick, &q, LIFT_LANE);
                }
                crosswalk(painter, b, c, plan.origin, full, m);
            } else if plan.bricks.iter().any(|b| b.distance(p) < BRICK_REACH) {
                if !crate::props::grounds::crosses(c.ends) {
                    brick_crosswalk(painter, c, plan.origin, [m.brick, m.pad]);
                }
            } else {
                crosswalk(painter, b, c, plan.origin, full, m);
            }
        }
        for (q, color) in mccaslin::paving() {
            let q: Vec<DVec2> = q.into_iter().map(|c| c - plan.origin).collect();
            if q.iter().any(|c| c.abs().max_element() < 1000.0) {
                painter.island(m.pad, &q, color);
            }
        }
        for q in mccaslin::concrete() {
            let q = q.map(|c| c - plan.origin);
            if q.iter().any(|c| c.abs().max_element() < 1000.0) {
                painter.polygon(m.pad, &q, LIFT_LANE / 2.0);
            }
        }
        for (paint, q) in boulder::paint() {
            let material = match paint {
                boulder::Paint::Brick => m.brick,
                boulder::Paint::Yellow => m.yellow,
                boulder::Paint::White => m.white,
            };
            let q = q.map(|c| c - plan.origin);
            if q.iter().any(|c| c.abs().max_element() < 1000.0) {
                painter.polygon(material, &q, LIFT_LINE);
            }
        }
        for (paint, q) in broadway::paint() {
            let (material, lift) = match paint {
                broadway::Paint::Red => (m.red_lane, LIFT_LANE),
                broadway::Paint::White => (m.white, LIFT_LANE),
                broadway::Paint::Green => (m.green_lane, LIFT_LINE),
            };
            let q = q.map(|c| c - plan.origin);
            if q.iter().any(|c| c.abs().max_element() < 1000.0) {
                painter.polygon(material, &q, lift);
            }
        }
        for (shapes, p, way) in boulder::stamps().into_iter().chain(broadway::stamps()) {
            let p = p - plan.origin;
            if full && p.abs().max_element() < 1000.0 {
                painter.stamp(m.white, &shapes, p, way);
            }
        }
    }
}

/// Share of a stripe's paint which tires wear off, by the place in the lanes.
fn rubbed(ways: &[ground::Way], p: DVec2) -> f64 {
    let lanes = ways.iter().map(|w| w.lanes(p).as_dvec2());
    let on = lanes
        .filter(|l| l.x >= 1.0 && l.y > -0.5 && l.y < l.x.floor() - 0.5)
        .map(|l| (l.y - l.y.round()).abs());
    // Tires pass a quarter of a lane from the middle, and stray.
    on.map(|x| 0.12 + 0.4 * (-((x - 0.26) / 0.13).powi(2)).exp())
        .fold(0.0, f64::max)
}

fn crosswalk(
    painter: &mut Painter,
    b: &SurfaceBuilder,
    c: &Crosswalk,
    origin: DVec2,
    full: bool,
    m: &GroundMaterials,
) {
    /// Stripes 2 ft wide with 4 ft between in Boulder, and 3 ft elsewhere, as
    /// measured in aerials of 26 crosswalks.
    const BAR: f64 = 0.61;
    let pitch = if in_boulder(c.middle().as_vec2()) {
        1.83
    } else {
        1.52
    };
    /// Width of the gutters, which only the full detail tells from the road.
    const GUTTER: f64 = 0.45;
    let middle = c.middle() - origin;
    let line = c.ends[1] - c.ends[0];
    let (across, half) = (line.normalize_or(c.along.perp()), line.length() / 2.0);
    let ways: Vec<ground::Way> = c.edges.iter().map(|&e| ground::Way::new(b, e)).collect();
    let ahead = c.along * (CROSSWALK_WIDTH / 2.0);
    let side = c.along.perp() * (BAR / 2.0);
    let size = rtd_core::geo::TILE_SIZE;
    // Stripes end before the gutter, and leave out medians.
    let margin = if full { 0.0 } else { GUTTER };
    let road = |p: DVec2| {
        let inside = p.cmpge(DVec2::ZERO).all() && p.cmplt(DVec2::splat(size)).all();
        !inside
            || painter.drape.ground(p.as_vec2()).is_some_and(|g| {
                matches!(g.1, Ground::Road(_) | Ground::BusPad | Ground::TrackSlab)
            })
    };
    let mut bars = Vec::new();
    for way in [1.0, -1.0] {
        let first = if way > 0.0 { 0 } else { 1 };
        for k in first.. {
            let d = k as f64 * pitch;
            if d > half + c.past[usize::from(way > 0.0)].unwrap_or(0.0) {
                break;
            }
            let p = middle + across * (way * d);
            let wide = side * (1.0 + 2.0 * margin / BAR);
            let fits = [
                ahead + wide,
                ahead - wide,
                -ahead + wide,
                -ahead - wide,
                DVec2::ZERO,
            ]
            .into_iter()
            .all(|o| road(p + o));
            if fits {
                bars.push(p);
            } else if d > half - 1.0 {
                break;
            }
        }
    }
    for p in bars {
        let wear = [-1.0, 0.0, 1.0]
            .map(|k| rubbed(&ways, origin + p + side * k))
            .iter()
            .sum::<f64>()
            / 3.0;
        painter.worn(
            m.white,
            &[
                p - ahead - side,
                p + ahead - side,
                p + ahead + side,
                p - ahead + side,
            ],
            LIFT_LINE,
            wear,
        );
    }
}

/// Brick between two bands of another material.
fn brick_crosswalk(
    painter: &mut Painter,
    c: &Crosswalk,
    origin: DVec2,
    [brick, band]: [MaterialId; 2],
) {
    const BAND: f64 = 0.4;
    let ends = c.reached().map(|p| p - origin);
    let h = CROSSWALK_WIDTH / 2.0;
    let mut strip = |m: MaterialId, from: f64, to: f64| {
        let [a, b] = [from, to].map(|d| c.along * d);
        let q = [ends[0] + a, ends[0] + b, ends[1] + b, ends[1] + a];
        painter.polygon(m, &q, LIFT_LANE);
    };
    strip(brick, BAND - h, h - BAND);
    strip(band, -h, BAND - h);
    strip(band, h - BAND, h);
}

/// Centers and words of the red panels along a bus lane in the middle: after one
/// signal, and before the next.
fn panels(len: f64, ends: [End; 2], forward: bool) -> Vec<(f64, &'static str)> {
    const WORDS: [&str; 2] = ["BUS", "ONLY"];
    let [enter, leave] = if forward { ends } else { [ends[1], ends[0]] };
    let last = len - leave.stop.map_or(leave.clear, |s| s + STOP_WIDTH) - 1.0 - PANEL / 2.0;
    let before = [last - PANEL_PITCH, last];
    let stops = leave.panels && before[0] > enter.clear;
    let room = if stops { before[0] - PANEL_PITCH } else { len };
    let after = || {
        let words = enter.after.into_iter().zip(WORDS);
        words.filter_map(|(s, word)| Some((s?, word)))
    };
    let mut out = Vec::new();
    if after().all(|(s, _)| s < room) {
        out.extend(after());
    }
    if stops {
        out.extend(before.into_iter().zip(WORDS));
    }
    if !forward {
        out.iter_mut().for_each(|p| p.0 = len - p.0);
    }
    out
}

/// White lines between a bus lane in the middle and the lanes for cars, before,
/// beside, and past a platform.
#[allow(clippy::too_many_arguments)]
fn beside_platform(
    painter: &mut Painter,
    g: &RoadGraph,
    ix: EdgeIx,
    r: &Ribbon,
    drift: &Drift,
    span: (f64, f64),
    panels: &[(f64, &str)],
    white: MaterialId,
) {
    /// From the line which guides drivers along the platform to the edge of the
    /// bus lane, and how far that line leads on ahead of the platform.
    const GUIDE: f64 = 2.1;
    const AHEAD: f64 = 4.0;
    /// Room for the gutter in front of the platform.
    const NOSE: f64 = 0.4;
    /// From the middle of a red panel.
    const CLEAR: f64 = PANEL / 2.0 + 0.5;
    let e = &g.edges[ix.ix()];
    let len = r.len();
    let edge = |i: usize, side: f64, s: f64| {
        f64::from(e.lane_offset(i)) + drift.lane(i, s) + side * f64::from(e.lanes[i].width) / 2.0
    };
    let guide = |s: f64| {
        let c = edge(0, 1.0, s) - GUIDE;
        (c - LINE / 2.0, c + LINE / 2.0)
    };
    if ribbon::platform(e).is_some() {
        let mut span = span;
        for &(s, _) in panels {
            if s < len / 2.0 {
                span.0 = span.0.max(s + CLEAR);
            } else {
                span.1 = span.1.min(s - CLEAR);
            }
        }
        painter.band(white, r, span, guide, LIFT_LINE);
        return;
    }
    let next = ribbon::strip_on(g, ix, e.to);
    let nose = next.is_some_and(|n| ribbon::platform(&g.edges[n.ix()]).is_some());
    if nose {
        let from = (len - AHEAD).max(span.0);
        painter.band(white, r, (from, len), guide, LIFT_LINE);
    }
    let to = if nose { len - NOSE } else { len };
    // The pair which runs between the lanes elsewhere parts here.
    for (i, side) in [(0, 1.0), (2, -1.0)] {
        let line = |s: f64| {
            let c = edge(i, side, s) - side * (WIDE / 2.0 + 0.04);
            (c - WIDE / 2.0, c + WIDE / 2.0)
        };
        painter.band(white, r, (span.0, span.1.min(to)), line, LIFT_LINE);
    }
}

/// A row of triangles from one point to the other, which point at the traffic
/// that comes along `dir`.
fn teeth(painter: &mut Painter, paint: MaterialId, ends: [DVec2; 2], dir: DVec2) {
    const PITCH: f64 = 0.7;
    const TOOTH: f64 = 0.5;
    const DEEP: f64 = 0.75;
    let middle = ends[0].midpoint(ends[1]);
    let along = (ends[1] - ends[0]).normalize_or_zero();
    let count = (ends[0].distance(ends[1]) / PITCH).floor();
    for k in 0..count as u32 {
        let c = middle + along * (f64::from(k) - (count - 1.0) / 2.0) * PITCH;
        let side = dir.perp() * TOOTH / 2.0;
        painter.polygon(paint, &[c - side, c + side, c - dir * DEEP], LIFT_LINE);
    }
}

#[allow(clippy::too_many_arguments)]
fn edge(
    painter: &mut Painter,
    b: &SurfaceBuilder,
    ix: EdgeIx,
    r: &Ribbon,
    drift: &Drift,
    plan: &Plan,
    full: bool,
    m: &GroundMaterials,
) {
    let g = &*b.roads;
    let e = &g.edges[ix.ix()];
    let len = r.len();
    let near = |s: f64| {
        let i = r.s.partition_point(|&x| x < s).min(r.p.len() - 1);
        let p = r.p[i];
        p.cmpge(DVec2::splat(-40.0)).all() && p.cmple(DVec2::splat(552.0)).all()
    };
    if !(0..=(len / 60.0) as usize + 1).any(|k| near(k as f64 * 60.0)) {
        return;
    }
    // Leads through an intersection, where only the trace shows the paint.
    let junction = |n: NodeIx| g.nodes[n.ix()].junction;
    let inner =
        e.traced.is_some() && junction(e.from).is_some() && junction(e.from) == junction(e.to);
    let ends = [plan.end(ix, true), plan.end(ix, false)];
    let start = ends[0].clear.min(len);
    let span = (start, (len - ends[1].clear).max(start));
    // Lines lead on through lanes which cross against these.
    let against = match e.traced {
        Some(_) => [None, None],
        None => [e.from, e.to].map(|n| against(g, ix, n)),
    };
    let across: Vec<Beside> = against
        .iter()
        .flatten()
        .flatten()
        .filter_map(|&o| Beside::new(b, o, plan.origin))
        .collect();
    let crossed = |p: DVec2| across.iter().any(|o| o.holds(g, p));
    let mut on: Vec<(f64, f64)> = Vec::new();
    for (k, limit) in [(0, span.0), (1, len - span.1)] {
        if against[k].is_none() {
            continue;
        }
        let (near, far) = ends[k].walk.unwrap_or((limit, limit));
        for (a, z) in [(0.0, near.min(limit)), (far, limit)] {
            if z - a > 0.5 {
                on.push(if k == 0 { (a, z) } else { (len - z, len - a) });
            }
        }
    }
    let center = |i: usize, s: f64| e.lane_offset(i) as f64 + drift.lane(i, s);
    let sides = |i: usize, s: f64| drift.sides(e, i, s);
    // Right edge of lane `i` and left edge of the next, averaged.
    let line = |i: usize, s: f64| (sides(i, s).1, sides(i + 1, s).0);
    let denver = xy(e.points[0]).length() < 13_000.0;

    let tile = (plan.origin + 256.0).as_vec2();
    let canyon = || crate::props::canyon::runs_through(xy(e.points[e.points.len() / 2]));
    let mountain =
        e.class < RoadClass::Secondary && (district(tile) == District::Foothills || canyon());
    // Plows and sand wear paint off, so crews repaint each summer.
    let [white, yellow_paint] = if rebuilt(e) || mountain {
        [m.new_white, m.new_yellow]
    } else {
        [m.white, m.yellow]
    };
    let way = LazyCell::new(|| ground::Way::new(b, ix));
    let uv = |p: Vec2| way.lanes(plan.origin + p.as_dvec2());
    if rebuilt(e) {
        let half = |s: f64| drift.half(e, s.clamp(0.0, len));
        // New asphalt runs through a junction to the next rebuilt stretch.
        let on = |n: NodeIx| {
            let mut edges = g.nodes[n.ix()].edges.iter();
            edges.any(|&x| x != ix && rebuilt(&g.edges[x.ix()]))
        };
        let on = |n: NodeIx| g.nodes[n.ix()].junction.is_none() && on(n);
        // Past the ends, to fill the wedge which opens where a street bends,
        // and past the middle, to meet the other direction.
        const PAST: f64 = 0.6;
        let from = if on(e.from) { -PAST } else { span.0 };
        let to = if on(e.to) {
            len + PAST
        } else {
            span.1.max(from)
        };
        let middle = if r.one_way { 0.2 } else { 0.0 };
        let past = if e.lanes[0].forward {
            [middle, 0.0]
        } else {
            [0.0, middle]
        };
        // Short, since the paths of tires fade out toward a junction.
        let count = ((to - from) / 8.0).ceil();
        let at = |k: u32| from + (to - from) * k as f64 / count;
        for k in 0..count as u32 {
            painter.mapped_band(
                m.fresh,
                r,
                (at(k), at(k + 1)),
                |s| (-half(s) - past[0], half(s) + past[1]),
                LIFT_LANE / 2.0,
                &uv,
                resurfaced,
            );
        }
    }
    let span = e.traced.as_ref().map_or(span, |t| t.shown(len));
    let concrete = broadway::concrete(xy(e.points[e.points.len() / 2]));
    // Colored lanes first, below the lines.
    for (i, l) in e.lanes.iter().enumerate() {
        if concrete && (e.link || l.kind == LaneKind::Bus) {
            painter.band(m.pad, r, (0.0, len), |s| sides(i, s), LIFT_LANE / 2.0);
        }
        match l.kind {
            LaneKind::Bus if middle_bus(e, i) => {
                // Panels only at junctions, under the words.
                for (s, _) in panels(len, ends, l.forward) {
                    painter.mapped_band(
                        m.red_lane,
                        r,
                        (s - PANEL / 2.0, s + PANEL / 2.0),
                        |s| (sides(i, s).0 + 0.12, sides(i, s).1 - 0.12),
                        LIFT_LANE,
                        &uv,
                        paved,
                    );
                }
            }
            LaneKind::Bus if painted(e) && denver && e.traced.is_none() || l.turns & RED != 0 => {
                painter.mapped_band(m.red_lane, r, span, |s| sides(i, s), LIFT_LANE, &uv, paved);
            }
            LaneKind::Bike if l.turns & GREEN != 0 => {
                let half = |s| sides(i, s);
                // Bars where cars cross the lane.
                let crossed =
                    (e.traced.as_ref()).is_some_and(|t| t.paint[i..=i + 1].contains(&Paint::Dots));
                let mut s = span.0;
                while crossed && s + BAR < span.1 {
                    painter.band(m.green_lane, r, (s, s + BAR), half, LIFT_LANE);
                    s += BAR + BAR_GAP;
                }
                if !crossed {
                    painter.band(m.green_lane, r, span, half, LIFT_LANE);
                }
                // Dashes lead through an intersection.
                for (n, from, to) in [(e.from, 0.0, span.0), (e.to, span.1, len)] {
                    let on = continuation(g, ix, n).filter(|_| !inner).is_some_and(|o| {
                        g.edges[o.ix()].lanes.iter().any(|l| l.turns & GREEN != 0)
                    });
                    let mut s = from + 0.6;
                    while on && s + 0.6 < to {
                        painter.band(m.green_lane, r, (s, s + 0.6), half, LIFT_LANE);
                        s += 1.6;
                    }
                }
            }
            LaneKind::Bike if full && e.traced.is_none() => {
                // Green where turning traffic crosses the lane.
                let arrive = if l.forward { ends[1] } else { ends[0] };
                if arrive.signal && against[usize::from(l.forward)].is_none() {
                    let s = if l.forward {
                        ((span.1 - 15.0).max(span.0), span.1)
                    } else {
                        (span.0, (span.0 + 15.0).min(span.1))
                    };
                    painter.band(m.green_lane, r, s, |s| sides(i, s), LIFT_LANE);
                }
            }
            _ => {}
        }
    }

    for i in (0..e.lanes.len()).filter(|&i| full && bike_buffer(e, i)) {
        let bars = ((span.1 - span.0) / BUFFER_BARS).round();
        for k in 0..bars as u32 {
            let middle = span.0 + (f64::from(k) + 0.5) * (span.1 - span.0) / bars;
            let (left, right) = sides(i, middle);
            if right - left < 0.9 {
                continue;
            }
            let half_bar = WIDE * SQRT_2 / 2.0;
            let half = (right - left) / 2.0 - half_bar;
            // Slants from the bike lane forward to the traffic.
            let bikes_right = e.lanes[i + 1].kind == LaneKind::Bike;
            let slope = if bikes_right == e.lanes[i].forward {
                -1.0
            } else {
                1.0
            };
            let across = |s: f64| {
                let x = (left + right) / 2.0 + (s - middle) * slope;
                (x - half_bar, x + half_bar)
            };
            painter.band(white, r, (middle - half, middle + half), across, LIFT_LINE);
        }
    }

    let others = beside(b, ix, plan.origin);
    let turns = turn_lane(g, ix);
    let streets = joined(b, r, plan.origin);
    // Stretches of a line outside the street which a link joins.
    let outside = |s: (f64, f64), offset: &dyn Fn(f64) -> f64| {
        if streets.is_empty() {
            return vec![s];
        }
        stretches(r, s, 0.5, offset, |p, _| {
            streets.iter().any(|o| o.covers(p))
        })
    };
    let express = beside_express(b, ix);
    let fast = e.class == RoadClass::Motorway;
    let width = if fast || mountain { FAST } else { LINE };
    let tolled = e.lanes.iter().any(|l| l.kind == LaneKind::Express);
    // Edge line on the right or on the left.
    let rim = |right: bool| match e.surface {
        _ if !fast => width,
        _ if express && !right || tolled && right => WIDE,
        Surface::Asphalt if right => WIDE,
        _ => FAST,
    };
    let measured = r.p.iter().any(|p| boulder::lined(p + plan.origin));
    // Traced lines leave out crosswalks, and end at the stop bars, which may lie
    // at an angle.
    let parts = |border: usize| {
        const SLANT: f64 = 8.0;
        let Some(t) = &e.traced else {
            return vec![span];
        };
        if span.1 <= span.0 {
            return vec![];
        }
        let [a, b] = [(0, span.0), (1, len - span.1)].map(|(k, clear)| {
            let x = t.border(border, if k == 0 { clear } else { len - clear });
            let over = |b: &&Bar| {
                let ends = clear > 0.5 && (b.middle() - clear).abs() < SLANT;
                ends && b.x[0] - 0.4 < x as f32 && b.x[1] + 0.4 > x as f32
            };
            let bar = t.stops[k].iter().find(over);
            bar.map_or(clear, |b| (b.at(x) + STOP_WIDTH / 2.0).clamp(0.0, len))
        });
        let crossed = ends.map(|e| e.stripes);
        Stripes::leave(crossed, len, (a, (len - b).max(a)), |s| t.border(border, s))
    };
    let strip = ribbon::spread(e).is_some() && middle_bus(e, 0);
    if strip {
        let panels = panels(len, ends, true);
        beside_platform(painter, g, ix, r, drift, span, &panels, white);
    }
    let borders = 0..e.lanes.len().saturating_sub(1);
    for (i, span) in borders.flat_map(|i| parts(i + 1).into_iter().map(move |s| (i, s))) {
        if strip && i < 2 {
            continue;
        }
        let (style, yellow) = between(e, i);
        if turns && yellow {
            continue;
        }
        let buffer = yellow && express && i == 0;
        let yellow = yellow && !buffer;
        let paint = if yellow { yellow_paint } else { white };
        let mid = |s: f64| {
            let (a, b) = line(i, s);
            // A turn lane which opens still lies on the lane beside.
            if a <= b + 0.5 {
                (a + b) / 2.0
            } else if e.lanes[i].forward {
                b
            } else {
                a
            }
        };
        let draw = |painter: &mut Painter, s: (f64, f64), o: f64, w: f64| {
            let left = if measured && !yellow {
                except(r, s, mid, |p, _| boulder::lined(p + plan.origin))
            } else if !across.is_empty() {
                except(r, s, mid, |p, _| crossed(p))
            } else {
                vec![s]
            };
            for s in left.into_iter().flat_map(|s| outside(s, &mid)) {
                painter.band(
                    paint,
                    r,
                    s,
                    |x| (mid(x) + o - w / 2.0, mid(x) + o + w / 2.0),
                    LIFT_LINE,
                );
            }
        };
        // On concrete, a black dash lies ahead of each white one.
        let contrast = |painter: &mut Painter, d: (f64, f64), within: (f64, f64)| {
            let s = if e.lanes[i].forward {
                (d.1, (d.1 + DASH).min(within.1))
            } else {
                ((d.0 - DASH).max(within.0), d.0)
            };
            if e.surface == Surface::Concrete && s.1 > s.0 {
                painter.band(
                    m.black,
                    r,
                    s,
                    |x| (mid(x) - width / 2.0, mid(x) + width / 2.0),
                    LIFT_LINE,
                );
            }
        };
        let dashes = |s: (f64, f64)| {
            let first = (s.0 / (DASH + GAP)).floor() as i64;
            let last = (s.1 / (DASH + GAP)).ceil() as i64;
            (first..=last)
                .map(move |k| {
                    let a = k as f64 * (DASH + GAP) + GAP / 2.0;
                    (a.max(s.0), (a + DASH).min(s.1))
                })
                .filter(|d| d.1 - d.0 > 0.4)
        };
        if style != Style::None && !across.is_empty() {
            for &s in &on {
                draw(painter, s, 0.0, width);
            }
            for s in on.iter().copied().chain([span]) {
                for (from, to) in except(r, s, mid, |p, _| !crossed(p)) {
                    let count = ((to - from) / (DOT + DOT_GAP)).round() as usize;
                    let half = |x| (mid(x) - LINE / 2.0, mid(x) + LINE / 2.0);
                    for k in 0..count {
                        let a = from + (k as f64 + 0.5) * (to - from) / count as f64 - DOT / 2.0;
                        painter.band(white, r, (a, a + DOT), half, LIFT_LINE);
                    }
                }
            }
        }
        match style {
            Style::None => {}
            Style::Solid if e.traced.is_some() => draw(painter, span, 0.0, width),
            Style::Solid
                if e.lanes[i..i + 2]
                    .iter()
                    .any(|l| l.kind == LaneKind::Shoulder) =>
            {
                let right = (e.lanes[i + 1].kind == LaneKind::Shoulder) == e.lanes[i].forward;
                let beyond = |p, dir| others.iter().any(|o| o.express(g, p, dir));
                for s in open(g, &others, r, span, mid) {
                    if yellow && e.link {
                        // White up to the nose, as the line across the gore.
                        let gore = |p, dir| others.iter().any(|o| o.near(g, p, dir, GORE));
                        for s in except(r, s, mid, gore) {
                            draw(painter, s, 0.0, rim(right));
                        }
                        for s in except(r, s, mid, |p, dir| !gore(p, dir)) {
                            let half = |x| (mid(x) - width / 2.0, mid(x) + width / 2.0);
                            painter.band(white, r, s, half, LIFT_LINE);
                        }
                        continue;
                    }
                    if !buffer {
                        draw(painter, s, 0.0, rim(right));
                        continue;
                    }
                    for s in except(r, s, mid, |p, dir| !beyond(p, dir)) {
                        draw(painter, s, 0.0, rim(right));
                    }
                    // The left edge of the road where the express lane has not
                    // begun.
                    for s in except(r, s, mid, beyond) {
                        let half = |x| (mid(x) - FAST / 2.0, mid(x) + FAST / 2.0);
                        painter.band(yellow_paint, r, s, half, LIFT_LINE);
                    }
                }
            }
            Style::Solid if !fast && !others.is_empty() => {
                // Dotted where traffic crosses to a ramp.
                for s in open(g, &others, r, span, mid) {
                    draw(painter, s, 0.0, width);
                }
                let ramp = |p, dir| others.iter().any(|o| o.covers(g, p, dir));
                for (from, to) in except(r, span, mid, |p, dir| !ramp(p, dir)) {
                    let mut a = from;
                    while a + DOT < to {
                        draw(painter, (a, a + DOT), 0.0, width);
                        a += DOT + DOT_GAP;
                    }
                }
            }
            Style::Solid => draw(painter, span, 0.0, width),
            Style::Wide => draw(painter, span, 0.0, WIDE),
            Style::DoubleWide => {
                // Up to the crosswalk at the platform's end.
                let beside = |p: DVec2, _| plan.platforms.within(p + plan.origin, 5.0);
                for s in except(r, span, mid, beside) {
                    for side in [-1.0, 1.0] {
                        draw(painter, s, side * (WIDE / 2.0 + 0.04), WIDE);
                    }
                }
                for s in except(r, span, mid, |p, dir| !beside(p, dir)) {
                    draw(painter, s, 0.0, WIDE);
                }
            }
            Style::Broken => dashes(span).for_each(|d| draw(painter, d, 0.0, width)),
            Style::Lane => {
                let forward = e.lanes[i].forward;
                let arrive = if forward { ends[1] } else { ends[0] };
                // Lines between two lanes which go straight on stay broken up to
                // the stop line, as at 20 signals seen in aerials of 2022.
                let only = |l: &Lane| l.arrows() != 0 && l.turns & TURN_THROUGH == 0;
                let solid = if only(&e.lanes[i]) != only(&e.lanes[i + 1]) {
                    arrive.solid
                } else {
                    0.0
                };
                let split = if forward {
                    (len - solid).clamp(span.0, span.1)
                } else {
                    solid.clamp(span.0, span.1)
                };
                let (loose, firm) = if forward {
                    ((span.0, split), (split, span.1))
                } else {
                    ((split, span.1), (span.0, split))
                };
                dashes(loose).for_each(|d| {
                    draw(painter, d, 0.0, width);
                    contrast(painter, d, loose);
                });
                if solid > 0.0 {
                    draw(painter, firm, 0.0, width);
                }
            }
            Style::DoubleSolid => {
                // Where a turn pocket is about to open, the lines part.
                for side in [-1.0, 1.0] {
                    let o = side * width;
                    painter.band(
                        paint,
                        r,
                        span,
                        |x| {
                            let (a, b) = line(i, x);
                            let c = if side < 0.0 { a.min(b) } else { a.max(b) } + o;
                            (c - width / 2.0, c + width / 2.0)
                        },
                        LIFT_LINE,
                    );
                }
            }
            Style::SolidBroken | Style::BrokenSolid => {
                let (solid, broken) = if style == Style::SolidBroken {
                    (-width, width)
                } else {
                    (width, -width)
                };
                draw(painter, span, solid, width);
                dashes(span).for_each(|d| draw(painter, d, broken, width));
            }
            Style::Stalls if full => {
                let out = if e.lanes[i + 1].kind == LaneKind::Parking {
                    1.0
                } else {
                    -1.0
                };
                for row in except(r, span, mid, |p, _| !marked(p + plan.origin)) {
                    let mut s = row.0 + 0.3;
                    while s < row.1 {
                        draw(painter, (s - 0.3, s + 0.3), 0.0, 0.1);
                        draw(painter, (s - 0.05, s + 0.05), out * 0.45, 0.9);
                        s += 6.7;
                    }
                }
            }
            Style::Stalls => {}
            Style::Dots => {
                let mut a = span.0;
                while a + DOT < span.1 {
                    draw(painter, (a, a + DOT), 0.0, width);
                    a += DOT + DOT_GAP;
                }
            }
        }
    }
    // Paint along the outer borders of a traced street.
    for (border, lane) in e
        .traced
        .iter()
        .flat_map(|t| [(0, 0), (t.paint.len() - 1, t.paint.len() - 2)])
    {
        let t = e.traced.as_ref().expect("filtered");
        let (style, yellow) = traced(e, t, border);
        let paint = if yellow { yellow_paint } else { white };
        let at = |s: f64| {
            let (a, b) = sides(lane, s);
            if border == 0 { a } else { b }
        };
        let offsets: &[f64] = match style {
            Style::None => &[],
            Style::DoubleSolid => &[-LINE, LINE],
            _ => &[0.0],
        };
        let w = if style == Style::Wide { WIDE } else { width };
        for o in offsets {
            for span in parts(border) {
                let line = |s: f64| (at(s) + o - w / 2.0, at(s) + o + w / 2.0);
                painter.band(paint, r, span, line, LIFT_LINE);
            }
        }
    }

    // Half of the double yellow line between bus lanes in the middle.
    if r.one_way && e.traced.is_none() && has_middle_bus(e) {
        let i = if e.lanes[0].forward {
            0
        } else {
            e.lanes.len() - 1
        };
        let side = if i == 0 { -1.0 } else { 1.0 };
        let w = e.lanes[i].width as f64 / 2.0 - LINE;
        painter.band(
            yellow_paint,
            r,
            span,
            |s| {
                let c = center(i, s) + side * w;
                (c - LINE / 2.0, c + LINE / 2.0)
            },
            LIFT_LINE,
        );
    }

    // Edge lines on roads without curbs.
    let last = e.lanes.len() - 1;
    if !r.curbed && e.traced.is_none() && e.class < RoadClass::Residential {
        for (i, side) in [(0, -1.0), (last, 1.0)] {
            let walled = || {
                let middle = r.p[r.p.len() / 2] - r.n[r.p.len() / 2] * center(i, len / 2.0);
                mccaslin::walled((middle + plan.origin).as_vec2())
            };
            if e.lanes[i].kind == LaneKind::Shoulder
                || e.lanes[i].kind == LaneKind::Bike && walled()
            {
                continue;
            }
            let left = (side < 0.0) == e.lanes[i].forward;
            if turns && left {
                continue;
            }
            let yellow = r.one_way && left && !express;
            let w = e.lanes[i].width as f64 / 2.0 - 0.25;
            let w = |s: f64| w + 0.22 * drift.verge(s) / VERGE;
            let c = |s: f64| center(i, s) + side * w(s);
            let clear = open(g, &others, r, span, c);
            for span in clear.into_iter().flat_map(|s| outside(s, &c)) {
                painter.band(
                    if yellow { yellow_paint } else { white },
                    r,
                    span,
                    |s| (c(s) - rim(!left) / 2.0, c(s) + rim(!left) / 2.0),
                    LIFT_LINE,
                );
            }
        }
    }

    for (forward, end) in [(true, ends[1]), (false, ends[0])] {
        let arriving: Vec<usize> = (0..e.lanes.len())
            .filter(|&i| {
                e.lanes[i].forward == forward
                    && !matches!(
                        e.lanes[i].kind,
                        LaneKind::Parking | LaneKind::Shoulder | LaneKind::Median
                    )
            })
            .collect();
        if arriving.is_empty() {
            continue;
        }
        // Distance from the junction's end to a position along the edge.
        let at = |d: f64| if forward { len - d } else { d };
        // `x` meters to the right of the centerline.
        let spot = |x: f64, d: f64| {
            let s = at(d);
            let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
            let t = (s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6);
            let dir = (r.p[k] - r.p[k - 1]).normalize_or(DVec2::X);
            let p = r.p[k - 1].lerp(r.p[k], t) - dir.perp() * x;
            (p, if forward { dir } else { -dir })
        };
        let place = |i: usize, d: f64| spot(center(i, at(d)), d);
        // Lanes which reach the crossing lanes one after the other stop one
        // after the other.
        let stepped =
            against[usize::from(forward)].is_some() && end.walk.is_none() && e.traced.is_none();
        let stop_at = |i: usize| {
            const BEFORE: f64 = 5.0;
            let stop = end.stop?;
            if !stepped {
                return Some(stop);
            }
            let i = arriving
                .iter()
                .rfind(|&&k| k <= i && travel(e.lanes[k].kind))?;
            let half = f64::from(e.lanes[*i].width) / 2.0;
            let touches = |d: &f64| {
                let (p, dir) = place(*i, *d);
                [-half, half].iter().any(|o| crossed(p + dir.perp() * *o))
            };
            let mut near = (0..120).rev().map(|k| f64::from(k) * 0.5);
            let first = near.find(|d| *d < len && touches(d));
            Some(first.map_or(stop, |d| d + BEFORE))
        };
        let control = if forward {
            e.control_to
        } else {
            e.control_from
        };
        if let Some(t) = &e.traced {
            for bar in &t.stops[usize::from(forward)] {
                // The centerline may bend within the width of the bar.
                let [(a, dir), (b, _)] =
                    [0, 1].map(|k| spot(f64::from(bar.x[k]), f64::from(bar.s[k])));
                let side = (b - a).normalize_or(-dir.perp()).perp() * (STOP_WIDTH / 2.0);
                let corners = [a - side, a + side, b + side, b - side];
                painter.polygon(white, &corners, LIFT_LINE);
            }
            for bar in t.yields[usize::from(forward)].iter().filter(|_| full) {
                let [a, b] = [0, 1].map(|k| spot(f64::from(bar.x[k]), f64::from(bar.s[k])));
                teeth(painter, white, [a.0, b.0], a.1);
            }
        } else if control == Control::Yield
            && let Some(stop) = end.stop
            && full
        {
            for &i in arriving.iter().filter(|&&i| travel(e.lanes[i].kind)) {
                let (p, dir) = place(i, stop);
                let side = dir.perp() * f64::from(e.lanes[i].width) / 2.0;
                teeth(painter, white, [p - side, p + side], dir);
            }
        } else if let Some(stop) = end.stop
            && (end.signal || e.class <= RoadClass::Tertiary)
        {
            let mut bars: Vec<(usize, usize, f64)> = Vec::new();
            for &i in &arriving {
                let stop = stop_at(i).unwrap_or(stop);
                match bars.last_mut() {
                    Some(b) if (b.2 - stop).abs() < 0.1 => b.1 = i,
                    _ => bars.push((i, i, stop)),
                }
            }
            for (a, b, stop) in bars {
                let (s0, s1) = (at(stop), at(stop + STOP_WIDTH));
                painter.band(
                    white,
                    r,
                    (s0.min(s1), s0.max(s1)),
                    |s| (sides(a, s).0 + 0.1, sides(b, s).1 - 0.1),
                    LIFT_LINE,
                );
            }
        }
        if !full {
            continue;
        }
        let reach = |d: f64| {
            let shown = e.traced.is_none() || (span.0..=span.1).contains(&at(d).clamp(0.0, len));
            (-1.0..len - 1.0).contains(&d) && shown
        };
        for &i in &arriving {
            let l = &e.lanes[i];
            let first = stop_at(i).unwrap_or(end.clear) + STOP_WIDTH;
            let near = place(i, first + 6.0).0 + plan.origin;
            if boulder::stamped(near) || l.kind == LaneKind::Bus && broadway::covers(near) {
                continue;
            }
            if travel(l.kind)
                && l.arrows() != 0
                && let Some(stop) = stop_at(i).or(end.past)
                && e.class <= RoadClass::Tertiary
            {
                let first = stop + STOP_WIDTH;
                let only = l.turns & TURN_THROUGH == 0;
                let yields = control == Control::Yield && e.link;
                if yields && reach(first + 6.0) {
                    let (p, f) = place(i, first + 6.0);
                    painter.stamp(white, &glyphs::word("YIELD", 2.4, 2.4), p, f);
                }
                let nearest = if yields { 13.0 } else { 6.0 };
                for d in [first + nearest, first + 27.0] {
                    if reach(d) {
                        let (p, f) = place(i, d);
                        painter.stamp(white, &glyphs::arrow(l.turns), p, f);
                    }
                }
                // The photos show few of these words, and the traces do not hold them.
                if only && !yields && e.traced.is_none() && reach(first + 17.0) {
                    let (p, f) = place(i, first + 17.0);
                    painter.stamp(white, &glyphs::word("ONLY", 1.9, 2.4), p, f);
                }
            }
            if middle_bus(e, i) {
                for (s, word) in panels(len, ends, forward) {
                    let (p, f) = place(i, if forward { len - s } else { s });
                    let word = glyphs::word(word, 2.3, PANEL as f32 - 0.5);
                    painter.stamp(white, &word, p - f * (PANEL / 2.0 - 0.25), f);
                }
            } else if l.kind == LaneKind::Bus && l.turns & BAY == 0 && painted(e) {
                let count = ((len - first) / 75.0).floor() as i32;
                for k in 0..=count {
                    // Traffic reads the nearer word first.
                    let d = len - 14.0 - k as f64 * 75.0;
                    if (d > first + 40.0 || (k == 0 && d > first + 12.0)) && reach(d) {
                        let (p, f) = place(i, d);
                        painter.stamp(white, &glyphs::word("BUS", 1.8, 2.4), p, f);
                        painter.stamp(white, &glyphs::word("ONLY", 2.0, 2.4), p + f * 5.0, f);
                    }
                }
            }
            if l.kind == LaneKind::CenterTurn && continuation(g, ix, e.to).is_none() {
                continue;
            }
            if l.kind == LaneKind::Bike {
                let count = ((len - first) / 60.0).floor() as i32;
                for k in 0..=count {
                    let d = len - 9.0 - k as f64 * 60.0;
                    let (p, f) = place(i, d);
                    let walled = mccaslin::walled((p + plan.origin).as_vec2());
                    let clear = [0.0, 2.5, 5.0].iter().all(|k| !crossed(p + f * *k));
                    if d > first + 4.0 && !walled && clear && reach(d) {
                        painter.stamp(white, &glyphs::bicycle(), p, f);
                        let head = glyphs::arrow(TURN_THROUGH);
                        painter.stamp(white, &head, p + f * 2.6, f);
                    }
                }
            }
        }
    }

    // Railroad crossings.
    let rail = |c: Control| matches!(c, Control::RailCrossing { .. });
    let between = rail(e.control_from) && rail(e.control_to) && len < 40.0;
    for (at_from, control) in [(true, e.control_from), (false, e.control_to)] {
        if !rail(control) || between {
            continue;
        }
        let forward = !at_from;
        for (i, l) in e.lanes.iter().enumerate() {
            if !travel(l.kind) || l.forward != forward {
                continue;
            }
            let d = 4.6;
            if len > d + 1.0 {
                let s = if forward {
                    (len - d - STOP_WIDTH, len - d)
                } else {
                    (d, d + STOP_WIDTH)
                };
                painter.band(
                    white,
                    r,
                    s,
                    |s| (sides(i, s).0 + 0.05, sides(i, s).1 - 0.05),
                    LIFT_LINE,
                );
            }
            if full && len > 26.0 && e.class <= RoadClass::Residential {
                let s = if forward { len - 24.0 } else { 24.0 };
                let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
                let t = (s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6);
                let dir = (r.p[k] - r.p[k - 1]).normalize_or(DVec2::X);
                let p = r.p[k - 1].lerp(r.p[k], t) - dir.perp() * center(i, s);
                painter.stamp(
                    white,
                    &glyphs::railroad(),
                    p,
                    if forward { dir } else { -dir },
                );
            }
        }
    }
}
