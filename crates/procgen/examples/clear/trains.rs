//! What stands in the space which trains need, and gates which guard no road.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{DVec2, DVec3, Vec2};
use rtd_core::geo::{self, TileId};
use rtd_core::network::{Mode, Network};
use rtd_core::world::{RailGraph, RoadClass, RoadGraph};
use rtd_procgen::streets::Streets;
use rtd_world::RailPath;
use rtd_world::surface::Ground;

use super::{Sample, Solid, cell, crosses};

/// The outside of a train, in meters.  In a curve of radius `r`, the middle of
/// a car leans in by `inside / r`, and the ends reach out by `outside / r`.
struct Body {
    half: f64,
    /// Top of the platforms beside the train.
    platform: f64,
    top: f64,
    inside: f64,
    outside: f64,
}

const LIGHT: Body = Body {
    half: 1.33,
    platform: 0.152,
    top: 3.8,
    inside: 7.5,
    outside: 24.0,
};
const COMMUTER: Body = Body {
    half: 1.6,
    platform: 1.219,
    top: 4.2,
    inside: 41.0,
    outside: 36.0,
};
/// Sway to each side.
const SWAY: f64 = 0.08;
/// Tightest curve that a train takes.
const TIGHTEST: f64 = 1.0 / 25.0;
/// Meters above the rail which a crossing's panels may stand out.
const FLUSH: f64 = 0.06;

/// Places a meter apart on every track in service, by the tiles which may hold
/// something beside them.
pub fn samples(
    net: &Network,
    rails: &RailGraph,
    near: impl Fn(DVec2) -> bool,
) -> HashMap<TileId, Vec<Sample>> {
    const BESIDE: f64 = 12.0;
    let mut found: Vec<Sample> = Vec::new();
    let mut seen: HashMap<[i64; 2], usize> = HashMap::new();
    let mut shapes = BTreeSet::new();
    for p in &net.patterns {
        let route = &net.routes[p.route.ix()];
        if route.mode == Mode::Bus || !shapes.insert((p.shape.0, p.route.0)) {
            continue;
        }
        let body = body(route.mode);
        let path = RailPath::from_shape(rails, &net.shapes[p.shape.ix()]);
        for i in 0..path.length as usize {
            let [a, b] = [i, i + 1].map(|i| path.at(i as f64));
            let q = a.pos.truncate();
            if !near(q) {
                continue;
            }
            let key = q.round().to_array().map(|v| v as i64);
            if let Some(&s) = seen.get(&key) {
                let s: &mut Sample = &mut found[s];
                if !s.route.split(' ').any(|r| r == route.short_name) {
                    s.route = format!("{} {}", s.route, route.short_name);
                }
                continue;
            }
            seen.insert(key, found.len());
            let bend = a.curvature.clamp(-TIGHTEST, TIGHTEST);
            // Positive curvature turns left.
            let reach = |inward: f64| {
                let by = if inward > 0.0 {
                    body.inside
                } else {
                    body.outside
                };
                body.half + SWAY + by * inward.abs()
            };
            found.push(Sample {
                from: a.pos,
                to: b.pos,
                route: route.short_name.clone(),
                mode: route.mode,
                sides: [reach(bend), reach(-bend)],
            });
        }
    }
    let mut out: HashMap<TileId, Vec<Sample>> = HashMap::new();
    for s in found {
        let q = s.from.truncate();
        let at = |q: DVec2| TileId::containing(q);
        let (lo, hi) = (at(q - BESIDE), at(q + BESIDE));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                out.entry(TileId { x, y }).or_default().push(Sample {
                    route: s.route.clone(),
                    ..s
                });
            }
        }
    }
    out
}

fn body(mode: Mode) -> &'static Body {
    match mode {
        Mode::CommuterRail => &COMMUTER,
        _ => &LIGHT,
    }
}

pub fn ground(g: Ground) -> &'static str {
    match g {
        Ground::Road(_) | Ground::Gutter => "ground: road",
        Ground::CurbFace | Ground::CurbTop | Ground::CurbRamp => "ground: curb",
        Ground::Wall => "ground: wall",
        Ground::Sidewalk | Ground::Paving | Ground::Tactile => "ground: sidewalk",
        Ground::Path | Ground::Trail => "ground: path",
        Ground::Median { .. } => "ground: median",
        Ground::BusPad => "ground: bus pad",
        Ground::TrackSlab => "ground: track slab",
        Ground::Ballast => "ground: ballast",
        Ground::Shoulder => "ground: shoulder",
        Ground::Platform => "ground: platform",
        Ground::Land(_) => "ground: land",
    }
}

/// The space of a train over one meter of track.
struct Space<'a> {
    s: &'a Sample,
    along: DVec2,
    left: DVec2,
    body: &'static Body,
}

impl<'a> Space<'a> {
    fn new(s: &'a Sample) -> Option<Self> {
        let along = (s.to - s.from).truncate();
        let left = along.try_normalize()?.perp();
        Some(Self {
            s,
            along,
            left,
            body: body(s.mode),
        })
    }

    /// Reach to one side, 0 for the left, at a height above the rail.
    fn reach(&self, side: usize, height: f64) -> f64 {
        let beside = height < self.body.platform + 0.1;
        self.s.sides[side] - if beside { SWAY + 0.05 } else { 0.0 }
    }

    fn holds(&self, q: DVec3) -> bool {
        let d = (q - self.s.from).truncate();
        let t = d.dot(self.along) / self.along.length_squared();
        let height = q.z - self.s.from.z - (self.s.to.z - self.s.from.z) * t;
        let off = d.dot(self.left);
        (0.0..=1.0).contains(&t)
            && (FLUSH..self.body.top).contains(&height)
            && off.abs() < self.reach(usize::from(off < 0.0), height)
    }

    /// Lines ahead and straight up which fill the space.
    fn lines(&self) -> Vec<[DVec3; 2]> {
        let s = self.s;
        let at = |p: DVec3, side: usize, k: f64, h: f64| {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let off = self.left * (sign * k * self.reach(side, h));
            p + off.extend(h)
        };
        let mut out = Vec::new();
        for (side, k) in [(0, 1.0), (0, 0.5), (0, 0.0), (1, 0.5), (1, 1.0)] {
            for h in [0.4, 1.4, 2.4, self.body.top] {
                out.push([at(s.from, side, k, h), at(s.to, side, k, h)]);
            }
            let split = self.body.platform + 0.1;
            for (lo, hi) in [(FLUSH, split - 0.001), (split, self.body.top)] {
                let foot = at(s.from, side, k, hi);
                out.push([foot + DVec3::Z * (lo - hi), foot]);
            }
        }
        out
    }
}

/// Rows of kind, latitude, longitude, meters of track, closest distance from the
/// middle of the track, lowest and highest point over the rail, lines, and the
/// nearest station.
pub fn report(samples: &[Sample], solid: &Solid, net: &Network) -> Vec<String> {
    /// Meters of track in one row.
    const LONG: f64 = 60.0;
    #[derive(Default)]
    struct Place<'a> {
        at: Vec<DVec3>,
        routes: BTreeSet<&'a str>,
        close: f64,
        height: [f64; 2],
    }
    let mut places: BTreeMap<(&str, [i64; 2]), Place> = BTreeMap::new();
    for s in samples {
        let Some(space) = Space::new(s) else { continue };
        let mut hits: BTreeMap<&str, Vec<DVec3>> = BTreeMap::new();
        let (a, b) = (s.from.truncate(), s.to.truncate());
        let (lo, hi) = (a.min(b) - 3.0, a.max(b) + 3.0);
        for x in cell(lo.x)..=cell(hi.x) {
            for y in cell(lo.y)..=cell(hi.y) {
                for (t, name) in solid.0.get(&(x, y)).into_iter().flatten() {
                    hits.entry(*name)
                        .or_default()
                        .extend(t.iter().filter(|q| space.holds(**q)));
                }
            }
        }
        for [a, b] in space.lines() {
            let m = (a + b) / 2.0;
            for (t, name) in solid.0.get(&(cell(m.x), cell(m.y))).into_iter().flatten() {
                if let Some(k) = crosses(a, b, t) {
                    hits.entry(*name).or_default().push(a.lerp(b, k));
                }
            }
        }
        for (name, at) in hits.into_iter().filter(|h| !h.1.is_empty()) {
            let c = (s.from.truncate() / LONG).floor();
            let p = places
                .entry((name, c.to_array().map(|v| v as i64)))
                .or_insert_with(|| Place {
                    close: f64::MAX,
                    height: [f64::MAX, f64::MIN],
                    ..Place::default()
                });
            p.at.push(s.from);
            p.routes.extend(s.route.split(' '));
            for q in at {
                let d = q - s.from;
                p.close = p.close.min(d.truncate().dot(space.left).abs());
                p.height = [p.height[0].min(d.z), p.height[1].max(d.z)];
            }
        }
    }
    let row = |((name, _), p): ((&str, _), Place)| {
        let at = p.at[p.at.len() / 2];
        let (lat, lon) = geo::unproject(at.truncate());
        let routes: Vec<&str> = p.routes.into_iter().collect();
        format!(
            "{name}\t{lat:.6}\t{lon:.6}\t{}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}",
            p.at.len(),
            p.close,
            p.height[0],
            p.height[1],
            routes.join(" "),
            station(net, at.truncate()),
        )
    };
    places.into_iter().map(row).collect()
}

/// Name of the closest rail stop, and meters to there.
fn station(net: &Network, p: DVec2) -> String {
    let rail = net.patterns.iter().filter(|q| {
        let mode = net.routes[q.route.ix()].mode;
        mode != Mode::Bus
    });
    let stops = rail.flat_map(|q| &q.stops).map(|s| {
        let s = &net.stops[s.stop.ix()];
        let [x, y, _] = s.pos.map(f64::from);
        (DVec2::new(x, y).distance(p), &s.name)
    });
    stops
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(String::new(), |(d, name)| format!("{name}\t{d:.0}"))
}

/// Pivot, direction when down, and length of a gate's arm.
type Arm = (DVec3, Vec2, f32);

/// Rows of fault, latitude, and longitude of the gates.
pub fn gates(arms: impl Iterator<Item = Arm>, streets: &Streets, roads: &RoadGraph) -> Vec<String> {
    /// Meters from the middle of a track which a mast and an arm need.
    const MAST: f32 = 2.4;
    const CLEAR: f32 = 1.8;
    let track = |p: Vec2, reach: f32| !streets.tracks(p, reach).is_empty();
    let road = |p: Vec2| streets.nearest(p, 25.0, |c| c <= RoadClass::Busway);
    let mut out = Vec::new();
    for (at, across, long) in arms {
        let p = at.truncate().as_vec2();
        let mid = p + across * (long / 2.0);
        // Traffic which the gate stops keeps the mast on the right.
        let way = -across.perp();
        let mut faults = Vec::new();
        if track(p, MAST) {
            faults.push("mast on the track");
        } else if (0..=(long * 2.0) as u32).any(|i| track(p + across * (i as f32 / 2.0), CLEAR)) {
            faults.push("arm over the track");
        }
        let meets =
            |sign: f32, far: u32| (1..=far).any(|i| track(mid + way * sign * i as f32, 1.0));
        match (meets(1.0, 25), meets(-1.0, 12)) {
            (true, true) => faults.push("between the tracks"),
            (false, true) => faults.push("faces away from the traffic"),
            (false, false) => faults.push("no track beyond"),
            _ => {}
        }
        if road(p).is_some_and(|r| r.curb() < -0.05) {
            faults.push("mast in the roadway");
        }
        match road(mid) {
            Some(r) if r.curb() < 0.0 && r.dir.dot(way).abs() > 0.5 => {
                let forward = r.dir.dot(way) > 0.0;
                let lanes = &roads.edges[r.edge.ix()].lanes;
                if !lanes.iter().any(|l| l.forward == forward) {
                    faults.push("guards lanes which leave");
                }
            }
            Some(r) if r.curb() < 0.0 => faults.push("arm along the road"),
            _ => faults.push("arm beside the road"),
        }
        let (lat, lon) = geo::unproject(at.truncate());
        let faults = if faults.is_empty() {
            "fine".to_owned()
        } else {
            faults.join(", ")
        };
        out.push(format!("gate: {faults}\t{lat:.6}\t{lon:.6}"));
    }
    out
}
