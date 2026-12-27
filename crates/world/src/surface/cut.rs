//! Ground cut open where paths lead down to a tunnel below a street.

use earcut::Earcut;
use glam::{DVec2, DVec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::underpasses::{Court, Cover, Underpass, measured};
use rtd_core::world::*;

use super::plan::{Lookup, Region, shape, unsnap};
use super::ribbon::{drivable, xy};

/// Meters along the paths from a tunnel's mouth within which they may lie below
/// the land.
pub const REACH: f64 = 60.0;
/// Width of the upright sides, seen from above.
pub(super) const RIM: f64 = 0.06;
/// Level ground beside a path.
const MARGIN: f64 = 0.5;
/// Rise of a bank for each meter away from the path.
const SLOPE: f64 = 0.5;
/// Meters from a cut within which a bank may reach the land.
const BANK: f64 = 14.0;
/// Meters of level ground which a street keeps beside the curb, and those of
/// other ways and tracks.
const STREET: f64 = 2.0;
const OTHER: f64 = 0.4;
const TRACK: f64 = 4.0;
/// Meters around a court within which the court's measured heights hold.
const BESIDE: f64 = 0.25;
/// Meters by which a path which leads down lies below the street, at the least.
const DEEP: f64 = 1.5;

/// Meters along open paths from the closest mouth of a tunnel for paths, by
/// node, up to `REACH`; infinite elsewhere.  Edges are the two nodes, the length,
/// and whether the path runs in a tunnel.
pub fn depths(
    nodes: usize,
    edges: impl Iterator<Item = (u32, u32, f64, bool)> + Clone,
) -> Vec<f64> {
    let mut out = vec![f64::INFINITY; nodes];
    for (a, b, _, _) in edges.clone().filter(|e| e.3) {
        (out[a as usize], out[b as usize]) = (0.0, 0.0);
    }
    loop {
        let mut changed = false;
        for (a, b, len, _) in edges.clone().filter(|e| !e.3) {
            for (a, b) in [(a as usize, b as usize), (b as usize, a as usize)] {
                let far = out[a] + len;
                if far < out[b] && far < REACH {
                    (out[b], changed) = (far, true);
                }
            }
        }
        if !changed {
            return out;
        }
    }
}

/// Measured underpasses which shape the tile at `origin`.
pub(super) fn near(origin: DVec2) -> impl Iterator<Item = &'static Underpass> {
    measured().iter().filter(move |u| {
        let rings = u.courts.iter().map(|c| &c.ring[..]);
        let steps = u.steps.iter().map(|s| &s.ends[..]);
        rings.chain(steps).any(|p| super::reaches(origin, p))
    })
}

/// Whether a tunnel ends at a measured opening, so that the ground needs no other.
pub(super) fn opened(origin: DVec2, line: &[DVec2]) -> bool {
    /// From the middle of an opening to a track.
    const TRACK: f64 = 3.0;
    let courts = near(origin).flat_map(|u| &u.courts);
    let mut openings = courts.filter(|c| c.cover == Some(Cover::Opening));
    openings.any(|c| {
        let middle = c.ring.iter().sum::<DVec2>() / c.ring.len() as f64;
        closest(line, middle - origin).2 < TRACK
    })
}

/// End of a tunnel for paths, in world coordinates.
#[derive(Clone, Copy, Debug)]
struct Mouth {
    at: DVec2,
    out: DVec2,
    /// Along the wall around the opening, which may cross the tunnel at an angle.
    side: DVec2,
    half: f64,
}

impl Mouth {
    /// The mouth of a tunnel `wide` meters wide which leads out to `at`.
    fn new(at: DVec2, out: DVec2, wide: f64) -> Self {
        /// Meters by which the map's tunnel may end too early or too late.
        const OFF: f64 = 3.0;
        let faces = measured().iter().flat_map(|u| &u.faces);
        let found = faces
            .map(|[a, b]| (a.midpoint(*b), *b - *a))
            .find(|(mid, d)| mid.distance(at) < OFF && d.perp_dot(out) < 0.0);
        let (at, side, half) = match found {
            Some((mid, d)) => (mid, d.normalize_or(out.perp()), d.length() / 2.0),
            None => (at, out.perp(), wide / 2.0),
        };
        Self {
            at,
            out,
            side,
            half,
        }
    }

    fn distance(&self, p: DVec2) -> f64 {
        let across = (p - self.at).dot(self.side).clamp(-self.half, self.half);
        p.distance(self.at + self.side * across)
    }

    /// Whether `p` lies in the thin wall across the opening.
    fn opens(&self, p: DVec2) -> bool {
        let q = p - self.at;
        q.perp_dot(self.side).abs() < 4.0 * RIM && q.dot(self.side).abs() < self.half
    }
}

/// Path which leads down to a mouth.
#[derive(Clone, Copy, Debug)]
struct Way {
    edge: EdgeIx,
    /// Meters from a mouth at both ends.
    far: [f64; 2],
}

/// Every path of the map which leads down to a tunnel.
#[derive(Debug, Default)]
pub(super) struct Sunken {
    ways: Vec<Way>,
    mouths: Vec<Mouth>,
    /// Tunnels with a street well above, sorted.
    deep: Vec<EdgeIx>,
}

fn length(e: &RoadEdge) -> f64 {
    let pieces = e.points.windows(2);
    pieces.map(|w| xy(w[0]).distance(xy(w[1]))).sum()
}

/// Height of the highest street which crosses above a tunnel.
fn above(g: &RoadGraph, near: &[u32], e: &RoadEdge) -> Option<f64> {
    let crossing = |a: &[[f32; 3]], b: &[[f32; 3]]| {
        let (p, q) = (xy(a[0]), xy(b[0]));
        let (d, e) = (xy(a[1]) - p, xy(b[1]) - q);
        let det = d.perp_dot(e);
        let (t, u) = ((q - p).perp_dot(e) / det, (q - p).perp_dot(d) / det);
        let on = 0.0..=1.0;
        (det.abs() > 1e-9 && on.contains(&t) && on.contains(&u))
            .then(|| f64::from(b[0][2]) + f64::from(b[1][2] - b[0][2]) * u)
    };
    let streets = near.iter().map(|i| &g.edges[*i as usize]);
    streets
        .filter(|s| drivable(s.class) && !s.tunnel)
        .flat_map(|s| s.points.windows(2))
        .flat_map(|b| e.points.windows(2).filter_map(move |a| crossing(a, b)))
        .reduce(f64::max)
}

impl Sunken {
    /// `near` lists the edges around a box of world coordinates.
    pub fn new(g: &RoadGraph, near: impl Fn(DVec2, DVec2) -> Vec<u32>) -> Self {
        /// Depth of a floor below what stands above, where no street does.
        const DROP: f64 = 3.5;
        /// The least depth of a floor below a street which leaves room for people.
        const ROOF: f64 = 2.2;
        let path = |e: &RoadEdge| !drivable(e.class) && !e.bridge && e.points.len() > 1;
        let paths: Vec<(u32, u32, f64, bool)> = g
            .edges
            .iter()
            .filter(|e| path(e))
            .map(|e| (e.from.0, e.to.0, length(e), e.tunnel))
            .collect();
        let far = depths(g.nodes.len(), paths.iter().copied());
        let open = |n: NodeIx| -> Vec<EdgeIx> {
            let edges = g.nodes[n.ix()].edges.iter().copied();
            edges
                .filter(|x| path(&g.edges[x.ix()]) && !g.edges[x.ix()].tunnel)
                .collect()
        };
        let mut out = Self::default();
        let mut taken = vec![false; g.edges.len()];
        for (i, e) in g.edges.iter().enumerate() {
            if !e.tunnel || !path(e) {
                continue;
            }
            let ends = e.points.iter().map(|p| xy(*p));
            let (lo, hi) = ends.fold((DVec2::MAX, DVec2::MIN), |b, p| (b.0.min(p), b.1.max(p)));
            let street = above(g, &near(lo, hi), e);
            let floor = |i: usize| f64::from(e.points[i][2]);
            let last = e.points.len() - 1;
            if street.is_some_and(|z| z - floor(0).max(floor(last)) > ROOF) {
                out.deep.push(EdgeIx(i as u32));
            }
            for (node, at, next) in [(e.from, 0, 1), (e.to, last, last - 1)] {
                if open(node).is_empty() {
                    continue;
                }
                let level = street.unwrap_or(floor(at) + DROP);
                let (p, q) = (xy(e.points[at]), xy(e.points[next]));
                let away = (p - q).normalize_or(DVec2::X);
                out.mouths.push(Mouth::new(p, away, e.width().into()));
                let mut queue = vec![node];
                while let Some(n) = queue.pop() {
                    for x in open(n) {
                        let e = &g.edges[x.ix()];
                        let low = e.points.iter().map(|p| f64::from(p[2]));
                        let low = low.fold(f64::MAX, f64::min);
                        let within = far[n.ix()] < REACH;
                        if !within || low > level - DEEP || taken[x.ix()] {
                            continue;
                        }
                        taken[x.ix()] = true;
                        out.ways.push(Way {
                            edge: x,
                            far: [e.from, e.to].map(|n| far[n.ix()]),
                        });
                        queue.push(if e.from == n { e.to } else { e.from });
                    }
                }
            }
        }
        out.ways.sort_by_key(|w| w.edge);
        out
    }

    /// Whether a tunnel for paths needs no opening besides the cuts at the ends.
    pub fn deep(&self, e: EdgeIx) -> bool {
        self.deep.binary_search(&e).is_ok()
    }

    fn holds(&self, e: EdgeIx) -> bool {
        self.ways.binary_search_by_key(&e, |w| w.edge).is_ok()
    }
}

/// Line with heights, relative to the tile.
struct Floor {
    p: Vec<DVec2>,
    z: Vec<f64>,
    half: f64,
}

/// Triangle of ground with measured heights, relative to the tile.
type Bed = [DVec3; 3];

fn beds(c: &Court, origin: DVec2) -> Vec<Bed> {
    if c.z.is_empty() {
        return vec![];
    }
    let p: Vec<DVec3> = (c.ring.iter().zip(&c.z))
        .map(|(p, z)| (*p - origin).extend(*z))
        .collect();
    let mut out: Vec<u32> = vec![];
    Earcut::new().earcut(p.iter().map(|p| [p.x, p.y]), &[], &mut out);
    let (triangles, _) = out.as_chunks::<3>();
    triangles.iter().map(|t| t.map(|i| p[i as usize])).collect()
}

/// Meters from `p` to a triangle, and the height at the closest point.
fn lift(t: &Bed, p: DVec2) -> (f64, f64) {
    let sides = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| (t[i], t[j]));
    let [a, b, c] = sides.map(|(a, b)| (b - a).truncate().perp_dot(p - a.truncate()));
    let area = a + b + c;
    if area.abs() > 1e-6 && [a, b, c].iter().all(|s| s * area >= 0.0) {
        return (0.0, (t[2].z * a + t[0].z * b + t[1].z * c) / area);
    }
    let edge = |(a, b): (DVec3, DVec3)| {
        let (_, t, d) = closest(&[a.truncate(), b.truncate()], p);
        (d, a.z + (b.z - a.z) * t)
    };
    let nearer = |a: (f64, f64), b: (f64, f64)| if b.0 < a.0 { b } else { a };
    sides.map(edge).into_iter().fold((f64::MAX, 0.0), nearer)
}

impl Floor {
    /// Whether piece `i` is of stairs, which do not set the ground beside them.
    fn stairs(&self, i: usize) -> bool {
        const RAMP: f64 = 0.35;
        (self.z[i + 1] - self.z[i]).abs() > RAMP * self.p[i].distance(self.p[i + 1])
    }
}

/// Closest point of a line, as the piece, the fraction, and the distance.
fn closest(line: &[DVec2], p: DVec2) -> (usize, f64, f64) {
    let near = line.windows(2).enumerate().map(|(i, w)| {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
        (i, t, p.distance(w[0] + d * t))
    });
    near.fold((0, 0.0, f64::MAX), |a, b| if b.2 < a.2 { b } else { a })
}

/// The cuts of one tile.  Positions are relative to the tile.
pub(super) struct Cut {
    /// The bottom of the cuts, and the same with the upright sides.
    pub open: Region,
    pub rim: Region,
    pub paved: Region,
    pub covers: Vec<(Cover, Region)>,
    inside: Lookup,
    /// Outlines of the bottom.
    sides: Vec<[DVec2; 2]>,
    floors: Vec<Floor>,
    /// Courts with walls, and the floors which run through each.
    rooms: Vec<(Lookup, Vec<usize>)>,
    beds: Vec<Bed>,
    /// Paths which stay up, with half of their width.
    upper: Vec<(Vec<DVec2>, f64)>,
    mouths: Vec<Mouth>,
    walls: Vec<Vec<DVec2>>,
}

/// What the ground is like beside a cut before the cut.
pub(super) struct Beside {
    pub z: f64,
    /// Meters to the closest street, to the closest driveway, and to a track.
    pub street: f64,
    pub minor: f64,
    pub track: f64,
}

impl Cut {
    /// `paths` are those of the tile and around, and `pavement` is what no cut
    /// reaches.  `strip` outlines a stretch of a line, given half of the width.
    pub fn new(
        sunken: &Sunken,
        g: &RoadGraph,
        paths: &[EdgeIx],
        origin: DVec2,
        pavement: &Region,
        strip: impl Fn(&[DVec2], (f64, f64), f64) -> Vec<DVec2>,
    ) -> Option<Self> {
        /// Past the curb and its back.
        const CLEAR: f64 = 0.35;
        /// Half of the widest gap between courts.
        const GAP: f64 = 0.25;
        const AROUND: f64 = 30.0;
        /// Meters from the mouth in which the opening narrows to the path.
        const FLARE: (f64, f64) = (1.5, 6.0);
        let close = |p: &DVec2| {
            let (low, high) = (DVec2::splat(-AROUND), DVec2::splat(TILE_SIZE + AROUND));
            p.cmpge(low).all() && p.cmple(high).all()
        };
        let local =
            |e: &RoadEdge| -> Vec<DVec2> { e.points.iter().map(|q| xy(*q) - origin).collect() };
        let mut floors = Vec::new();
        let mut parts = Vec::new();
        for w in sunken.ways.iter().filter(|w| paths.contains(&w.edge)) {
            let e = &g.edges[w.edge.ix()];
            let p = local(e);
            if !p.iter().any(close) {
                continue;
            }
            let half = f64::from(e.width()) / 2.0;
            let len = length(e);
            let reach = w.far.map(|f| (REACH - f).max(0.0));
            let stretches = if reach[0] + reach[1] >= len {
                [(0.0, len), (0.0, 0.0)]
            } else {
                [(0.0, reach[0]), (len - reach[1], len)]
            };
            for s in stretches.into_iter().filter(|s| s.1 - s.0 > 0.1) {
                parts.push(shape(strip(&p, s, half + MARGIN)));
            }
            floors.push(Floor {
                p,
                z: e.points.iter().map(|q| q[2].into()).collect(),
                half,
            });
        }
        for s in near(origin).flat_map(|u| &u.steps) {
            let p = s.ends.map(|p| p - origin).to_vec();
            let half = s.width / 2.0;
            let len = p[0].distance(p[1]);
            parts.push(shape(strip(&p, (0.0, len), half)));
            floors.push(Floor {
                p,
                z: s.z.to_vec(),
                half,
            });
        }
        let courts: Vec<&Court> = near(origin).flat_map(|u| &u.courts).collect();
        let beds: Vec<Bed> = courts.iter().flat_map(|c| beds(c, origin)).collect();
        if floors.is_empty() && beds.is_empty() {
            return None;
        }
        // Paths meet at angles.
        for f in &floors {
            for p in [f.p[0], f.p[f.p.len() - 1]] {
                let turn = |k| DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / 12.0);
                parts.push(shape((0..12).map(|k| p + turn(k) * (f.half + MARGIN))));
            }
        }
        let mouths: Vec<Mouth> = sunken
            .mouths
            .iter()
            .map(|m| Mouth {
                at: m.at - origin,
                ..*m
            })
            .filter(|m| close(&m.at))
            .collect();
        let quad = |m: &Mouth, wide: [f64; 2], out: [f64; 2]| {
            let at = |k: usize, sign: f64| m.at + m.out * out[k] + m.side * (sign * wide[k]);
            shape([at(0, -1.0), at(1, -1.0), at(1, 1.0), at(0, 1.0)])
        };
        for m in &mouths {
            parts.push(quad(m, [m.half; 2], [0.0, FLARE.0]));
            parts.push(quad(m, [m.half, m.half.min(2.0)], [FLARE.0, FLARE.1]));
        }
        let ring = |c: &Court| shape(c.ring.iter().map(|p| *p - origin));
        parts.extend(courts.iter().copied().map(ring));
        // The street and the tunnel's roof go on behind the mouth.
        let behind: Vec<_> = mouths
            .iter()
            .map(|m| quad(m, [m.half + 1.5; 2], [0.0, -3.0]))
            .collect();
        // The gap below a wall between two courts belongs to the bottom.
        let open = Region::union(&parts)
            .offset(GAP)
            .offset(-GAP)
            .minus(&pavement.offset(CLEAR))
            .minus(&Region::union(&behind))
            .offset(-0.2)
            .offset(0.2)
            .tidy(2.0, 0.012);
        if open.contours.is_empty() {
            return None;
        }
        let paved: Vec<_> = courts.iter().filter(|c| c.paved).map(|c| ring(c)).collect();
        let rooms = courts.iter().filter(|c| c.walled && c.z.is_empty());
        let rooms = rooms.map(|c| {
            // With the outline.
            let inside = Lookup::new(&Region::union(&[ring(c)]).offset(0.1));
            let enters = |f: &Floor| {
                f.p.windows(2).any(|w| {
                    let n = w[0].distance(w[1]).ceil().max(1.0);
                    (0..=n as usize).any(|i| inside.contains(w[0].lerp(w[1], i as f64 / n)))
                })
            };
            let within: Vec<usize> = (0..floors.len()).filter(|&k| enters(&floors[k])).collect();
            (inside, within)
        });
        let rooms: Vec<(Lookup, Vec<usize>)> = rooms.filter(|r| !r.1.is_empty()).collect();
        let covers = [Cover::Ballast, Cover::Land, Cover::Opening].map(|k| {
            let all = courts.iter().filter(|c| c.cover == Some(k));
            (k, Region::union(&all.map(|c| ring(c)).collect::<Vec<_>>()))
        });
        let around = |c: &Court| {
            let mut line: Vec<DVec2> = c.ring.iter().map(|p| *p - origin).collect();
            line.extend(line.first().copied());
            line
        };
        let sides = open.contours.iter().flat_map(|c| {
            let p: Vec<DVec2> = c.iter().map(|&p| unsnap(p)).collect();
            (0..p.len())
                .map(|i| [p[i], p[(i + 1) % p.len()]])
                .collect::<Vec<_>>()
        });
        let upper = paths
            .iter()
            .filter(|e| !sunken.holds(**e))
            .map(|e| &g.edges[e.ix()])
            .map(|e| (local(e), f64::from(e.width()) / 2.0))
            .filter(|(p, _)| p.iter().any(close))
            .collect();
        Some(Self {
            inside: Lookup::new(&open),
            sides: sides.collect(),
            rim: open.nudge(RIM),
            paved: Region::union(&paved),
            covers: covers.into(),
            walls: courts
                .iter()
                .filter(|c| c.walled)
                .map(|c| around(c))
                .collect(),
            open,
            floors,
            rooms,
            beds,
            upper,
            mouths,
        })
    }

    /// Whether `p` lies where people walk into a tunnel.
    pub fn opens(&self, p: DVec2) -> bool {
        self.mouths.iter().any(|m| m.opens(p))
    }

    /// Measured height at `p`, on or right beside such ground.
    fn bed(&self, p: DVec2) -> Option<f64> {
        let near = self.beds.iter().map(|t| lift(t, p));
        let (d, z) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (d < BESIDE || self.floors.is_empty()).then_some(z)
    }

    /// Height of the bottom around `p`.
    fn floor(&self, p: DVec2) -> f64 {
        if let Some(z) = self.bed(p) {
            return z;
        }
        /// Meters from stairs within which only the stairs count.
        const STAIRS: f64 = 0.05;
        // Paths beyond the wall of a court do not set the floor inside.
        let room = self.rooms.iter().find(|r| r.0.contains(p));
        let (mut sum, mut total) = (0.0, 0.0);
        for (k, f) in self.floors.iter().enumerate() {
            if room.is_some_and(|r| !r.1.contains(&k)) {
                continue;
            }
            let (i, t, d) = closest(&f.p, p);
            let away = (d - f.half).max(0.0);
            let z = f.z[i] + (f.z[i + 1] - f.z[i]) * t;
            let w = match f.stairs(i) {
                true if away < STAIRS => return z,
                true => 1e-6,
                false => 1.0 / (0.05 + away).powi(3),
            };
            sum += z * w;
            total += w;
        }
        sum / total
    }

    /// Meters for a bank outside `q`, a point of the outline.
    fn room(&self, q: DVec2, b: &Beside) -> f64 {
        let walled = |w: &Vec<DVec2>| closest(w, q).2 < 0.1;
        if self.walls.iter().any(walled) {
            return 0.0;
        }
        let paths = self
            .upper
            .iter()
            .map(|(p, half)| closest(p, q).2 - half - OTHER);
        let mouths = self.mouths.iter().map(|m| m.distance(q));
        let ways = [b.street - STREET, b.minor - OTHER, b.track - TRACK];
        let room = paths.chain(mouths).chain(ways).fold(f64::MAX, f64::min);
        room.max(0.0)
    }

    /// Height of the ground at `p`, given the height without a cut and what lies
    /// at a point beside.
    pub fn carve(&self, p: DVec2, top: f64, at: impl Fn(DVec2) -> Beside) -> f64 {
        let near = |[a, b]: &&[DVec2; 2]| {
            p.cmpge(a.min(*b) - BANK).all() && p.cmple(a.max(*b) + BANK).all()
        };
        let sides = self.sides.iter().filter(near).map(|[a, b]| {
            let d = *b - *a;
            let t = ((p - *a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let q = *a + d * t;
            (p.distance(q), q)
        });
        let nearest = sides.min_by(|a, b| a.0.total_cmp(&b.0));
        if self.inside.contains(p) || nearest.is_some_and(|n| n.0 < RIM / 3.0) {
            return self.bed(p).unwrap_or_else(|| top.min(self.floor(p)));
        }
        let Some((d, q)) = nearest.filter(|n| n.0 < BANK) else {
            return top;
        };
        let floor = self.floor(q);
        // Outside the upright side.
        let beside = at(q + (p - q) / d * RIM);
        let drop = beside.z - floor;
        if drop <= 0.0 {
            return top;
        }
        let wall = (drop - SLOPE * self.room(q, &beside)).max(0.0);
        let bank = floor + (wall + SLOPE * (d - RIM).max(0.0)) * (d / RIM).min(1.0);
        top.min(bank)
    }

    /// Points where the ground bends.
    pub fn points(&self) -> Vec<DVec2> {
        const STEP: f64 = 2.0;
        /// Past the end of a court's height, for an upright step.
        const PAST: f64 = BESIDE + 0.02;
        /// Meters between points on the bottom, where the coarse sheet and the fine
        /// one have to agree.
        const GRID: f64 = 1.5;
        let mut out = Vec::new();
        let ends = self.sides.iter().flatten().copied();
        let (lo, hi) = ends.fold((DVec2::MAX, DVec2::MIN), |b, p| (b.0.min(p), b.1.max(p)));
        let (lo, hi) = (lo.max(DVec2::ZERO), hi.min(DVec2::splat(TILE_SIZE)));
        let n = ((hi - lo) / GRID).ceil().max(DVec2::ZERO).as_uvec2();
        let clear = |p: &DVec2| {
            let sides = self.sides.iter().map(|s| closest(s, *p).2);
            self.inside.contains(*p) && sides.fold(f64::MAX, f64::min) > GRID / 3.0
        };
        let grid = (0..n.x).flat_map(|i| (0..n.y).map(move |j| DVec2::new(i.into(), j.into())));
        out.extend(grid.map(|k| lo + (k + 0.5) * GRID).filter(clear));
        for [a, b] in &self.sides {
            let n = (a.distance(*b) / STEP).ceil().max(1.0);
            // Outlines run counterclockwise, so the outside is to the right.
            let away = -(*b - *a).normalize_or_zero().perp();
            for i in 0..n as usize {
                let q = a.lerp(*b, (i as f64 + 0.5) / n);
                out.extend([1.0, 3.0, 6.0].map(|d| q + away * d));
            }
        }
        out.retain(|p| !self.inside.contains(*p));
        for f in &self.floors {
            for (i, w) in f.p.windows(2).enumerate() {
                let n = (w[0].distance(w[1]) / STEP).ceil().max(1.0);
                let on = (0..n as usize).map(|i| w[0].lerp(w[1], i as f64 / n));
                if f.stairs(i) {
                    let side = (w[1] - w[0]).normalize_or_zero().perp() * (f.half + 0.12);
                    out.extend(on.clone().flat_map(|q| [q + side, q - side]));
                }
                out.extend(on);
            }
        }
        for t in &self.beds {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (a.truncate(), b.truncate());
                let n = a.distance(b).ceil().max(1.0);
                let side = (b - a).normalize_or_zero().perp() * PAST;
                let on = (0..n as usize).map(|i| a.lerp(b, i as f64 / n));
                let on = on.flat_map(|q| [q, q + side, q - side]);
                out.extend(on.filter(|p| self.inside.contains(*p)));
            }
        }
        let on = |p: &DVec2| p.cmpgt(DVec2::ZERO).all() && p.cmplt(DVec2::splat(TILE_SIZE)).all();
        out.retain(on);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tunnel from (0, 0) to the south, and a path which climbs to the north.
    fn cut() -> Cut {
        let ring = [(-2.0, 0.0), (2.0, 0.0), (2.0, 40.0), (-2.0, 40.0)];
        let open = Region::union(&[shape(ring.map(|p| DVec2::from(p) + 100.0))]);
        let at = DVec2::splat(100.0);
        let p: Vec<DVec2> = open.contours[0].iter().map(|&p| unsnap(p)).collect();
        Cut {
            inside: Lookup::new(&open),
            sides: (0..4).map(|i| [p[i], p[(i + 1) % 4]]).collect(),
            rim: open.nudge(RIM),
            paved: Region::default(),
            covers: vec![],
            open,
            floors: vec![Floor {
                p: vec![at, at + DVec2::Y * 40.0],
                z: vec![-3.0, 0.0],
                half: 1.5,
            }],
            rooms: vec![],
            beds: vec![],
            upper: vec![],
            mouths: vec![Mouth::new(at, DVec2::Y, 4.0)],
            walls: vec![],
        }
    }

    fn open_land(_: DVec2) -> Beside {
        Beside {
            z: 0.0,
            street: f64::MAX,
            minor: f64::MAX,
            track: f64::MAX,
        }
    }

    #[test]
    fn a_bank_rises_to_the_land_and_a_wall_holds_the_street() {
        let c = cut();
        let beside = DVec2::new(103.0, 110.0);
        let bank = c.carve(beside, 0.0, open_land);
        assert!((-2.0..-1.2).contains(&bank), "{bank}");
        let street = |p| Beside {
            street: 1.0,
            ..open_land(p)
        };
        assert_eq!(c.carve(beside, 0.0, street), 0.0);
        assert!(c.carve(DVec2::new(100.0, 110.0), 0.0, street) < -2.0);
    }

    #[test]
    fn measured_ground_may_rise_above_the_land() {
        let c = Court {
            ring: [(98.0, 100.0), (102.0, 100.0), (102.0, 140.0), (98.0, 140.0)]
                .map(DVec2::from)
                .to_vec(),
            z: vec![-3.0, -3.0, 1.0, 1.0],
            walled: false,
            paved: false,
            cover: None,
        };
        let cut = Cut {
            beds: beds(&c, DVec2::ZERO),
            ..cut()
        };
        for (y, z) in [(110.0, -2.0), (135.0, 0.5)] {
            let got = cut.carve(DVec2::new(100.5, y), 0.0, open_land);
            assert!((got - z).abs() < 1e-9, "{got}");
        }
    }

    #[test]
    fn the_land_above_the_tunnel_stays() {
        let c = cut();
        assert_eq!(c.carve(DVec2::new(100.0, 99.0), 0.0, open_land), 0.0);
        assert!(c.opens(DVec2::new(101.0, 99.95)));
    }

    #[test]
    fn depths_stop_at_a_tunnel_and_past_the_reach() {
        let edges = [(0, 1, 30.0, true), (1, 2, 40.0, false), (2, 3, 40.0, false)];
        let far = depths(4, edges.into_iter());
        assert_eq!(far, [0.0, 0.0, 40.0, f64::INFINITY]);
    }
}
