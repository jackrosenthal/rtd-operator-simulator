//! Spaces for cars along the curbs, and who stands in them.  Parked cars far
//! away are only scenery, which finds the same cars here as [`Traffic`] puts
//! near the player.

use std::sync::{Arc, LazyLock};

use glam::{DVec2, DVec3, IVec2};
use rand::RngExt;
use rand_pcg::Pcg32;
use rtd_core::network::{Mode, Network, ShapeIx};
use rtd_core::world::{EdgeIx, RoadClass, RoadEdge, RoadGraph};
use rtd_core::{assets, geo};
use rtd_world::surface::ribbon::street;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::geom::{Line, xy};
use crate::streets::{Road, Street, Streets};
use crate::traffic::{Traffic, hash};
use crate::vehicle::{Kind, VehicleId};

/// Room for each parked car, in meters.
const STALL: f64 = 6.7;
/// Number of the first space at the left curb.
const LEFT: usize = 1 << 16;
/// Seconds after which another car stands in a space.
const STAY: f64 = 4000.0;
/// Meters around a stop where nobody parks.
pub(crate) const STOP: f64 = 32.0;
/// Half the width of a car, and room to pass.
const CAR: f64 = 1.2;
/// Same beside a bus which goes straight.
const TIGHT: f64 = 0.95;
/// Half the width of the widest car, and a little room to stand off center.
const WIDEST: f64 = 1.05;
/// Half the width of a [`Way`] without bends.
const HALF: f64 = 1.65;
/// Meters by which a slight bend widens a [`Way`].
const SLIGHT: f64 = 0.1;

/// Meters along the curb to the front of the car in a space.
pub(crate) fn stall(k: usize) -> f64 {
    7.0 + (k as f64 + 0.9) * STALL
}

/// A shape, and where the shape crosses a cell, in meters.
type Ride = (ShapeIx, f32, f32);

/// Part of a bus's way: a point, the way to the next point, and the widest
/// which the bus gets there on each side.
pub(crate) type Way = (DVec2, DVec2, f64);

/// Meters between a point and a stretch of a bus's way.
pub(crate) fn apart(p: DVec2, &(q, d, _): &Way) -> f64 {
    let f = ((p - q).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (q + d * f).distance(p)
}

pub(crate) const CELL: f64 = 200.0;

pub(crate) fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

/// Cells which a line crosses.
pub(crate) fn touched(line: &[DVec2]) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / 90.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let c = cell(w[0].lerp(w[1], k as f64 / n as f64));
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

/// Parts of shapes in each cell, in meters along the shape.
pub(crate) struct Rides {
    buses: FxHashMap<(i32, i32), Vec<Ride>>,
    /// Light rail, which runs along and across streets.
    trains: FxHashMap<(i32, i32), Vec<Ride>>,
}

impl Rides {
    pub fn new(graph: &RoadGraph, net: &Network) -> Self {
        let mut rides: FxHashMap<(i32, i32), Vec<Ride>> = FxHashMap::default();
        let mut trains: FxHashMap<(i32, i32), Vec<Ride>> = FxHashMap::default();
        let mut seen = FxHashSet::default();
        for p in &net.patterns {
            let mode = net.routes[p.route.ix()].mode;
            if mode == Mode::CommuterRail || !seen.insert(p.shape) {
                continue;
            }
            let shape = &net.shapes[p.shape.ix()];
            if mode == Mode::LightRail {
                for (w, d) in shape.path.windows(2).zip(shape.dist.windows(2)) {
                    for c in touched(&[xy(w[0]), xy(w[1])]) {
                        trains.entry(c).or_default().push((p.shape, d[0], d[1]));
                    }
                }
                continue;
            }
            for l in &shape.legs {
                let points = match l.edge {
                    Some(e) => &graph.edges[e as usize].points[..],
                    None => {
                        let from = shape.dist.partition_point(|d| *d < l.start);
                        let to = shape.dist.partition_point(|d| *d < l.end);
                        &shape.path[from.saturating_sub(1)..(to + 1).min(shape.path.len())]
                    }
                };
                let line: Vec<DVec2> = points.iter().map(|p| xy(*p)).collect();
                for c in touched(&line) {
                    rides.entry(c).or_default().push((p.shape, l.start, l.end));
                }
            }
        }
        Self {
            buses: rides,
            trains,
        }
    }

    /// Bus shapes which cross the cells of a box.
    pub fn shapes(&self, low: DVec2, high: DVec2) -> Vec<ShapeIx> {
        let (low, high) = (cell(low), cell(high));
        let mut shapes: Vec<ShapeIx> = (low.1..=high.1)
            .flat_map(|y| (low.0..=high.0).map(move |x| (x, y)))
            .filter_map(|c| self.buses.get(&c))
            .flatten()
            .map(|r| r.0)
            .collect();
        shapes.sort_unstable_by_key(|s| s.0);
        shapes.dedup();
        shapes
    }

    /// Where RTD buses go in a box.  The rear cuts in on a bend; past the
    /// bend, a bus straightens over about `settle` meters.
    pub fn ways(&self, net: &Network, low: DVec2, high: DVec2, settle: f64) -> Vec<Way> {
        let (a, b) = (cell(low), cell(high));
        let mut parts: Vec<Ride> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.buses.get(&c))
            .flatten()
            .copied()
            .collect();
        parts.sort_by_key(|a| (a.0.0, a.1.to_bits()));
        parts.dedup();
        let mut ways = Vec::new();
        for (shape, start, end) in parts {
            let s = &net.shapes[shape.ix()];
            let from = s.dist.partition_point(|d| *d < start - 15.0);
            let to = s.dist.partition_point(|d| *d < end + 15.0);
            let range = from.saturating_sub(1)..(to + 1).min(s.path.len());
            let path: Vec<DVec2> = s.path[range].iter().map(|p| xy(*p)).collect();
            let mut left = 0.0_f64;
            for (i, w) in path.windows(2).enumerate() {
                let (a, b) = (i.saturating_sub(3), (i + 4).min(path.len() - 1));
                let along: f64 = path[a..=b].windows(2).map(|w| w[0].distance(w[1])).sum();
                let turn = (path[a + 1] - path[a]).angle_to(path[b] - path[b - 1]);
                let bend = turn.abs() / along.max(5.0);
                let cut = (22.0 * bend).min(2.0).max(left);
                left = cut * (-w[0].distance(w[1]) / settle).exp();
                let (least, most) = (w[0].min(w[1]), w[0].max(w[1]));
                if !(most.cmpge(low).all() && least.cmple(high).all()) {
                    continue;
                }
                ways.push((w[0], w[1] - w[0], HALF + cut));
            }
        }
        ways
    }

    /// Tracks of light rail in a box.
    fn tracks(&self, net: &Network, low: DVec2, high: DVec2) -> Vec<Way> {
        let (a, b) = (cell(low), cell(high));
        let mut parts: Vec<&Ride> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.trains.get(&c))
            .flatten()
            .collect();
        parts.sort_by_key(|r| (r.0.0, r.1.to_bits()));
        parts.dedup();
        let way = |r: &Ride| {
            let s = &net.shapes[r.0.ix()];
            let i = s.dist.partition_point(|d| *d < r.2).max(1);
            let (p, q) = (xy(s.path[i - 1]), xy(s.path[i]));
            let meets = p.max(q).cmpge(low).all() && p.min(q).cmple(high).all();
            meets.then_some((p, q - p, HALF))
        };
        parts.into_iter().filter_map(way).collect()
    }

    /// Whether a car with the front at `p` would stand in the way of trains.
    pub fn on_tracks(&self, net: &Network, p: DVec2, facing: DVec2) -> bool {
        let tracks = self.tracks(net, p - 15.0, p + 15.0);
        let near = |p: DVec2| tracks.iter().any(|w| apart(p, w) < w.2 + CAR);
        (0..3).any(|n| near(p - facing * (2.4 * n as f64)))
    }

    /// Meters from the middle of each space along a curb which the car may take
    /// up to either side, where a car fits.  The way of a bus may touch the curb,
    /// e.g., after a ramp or before a turn, and tracks may cross the street.
    pub fn stalls(&self, net: &Network, curb: &Line) -> Vec<Option<f64>> {
        let (low, high) = curb.p.iter().fold((DVec2::MAX, DVec2::MIN), |b, p| {
            (b.0.min(p.truncate() - 15.0), b.1.max(p.truncate() + 15.0))
        });
        let ways = self.ways(net, low, high, 12.0);
        let tracks = self.tracks(net, low, high);
        let on_track = |p: DVec2| tracks.iter().any(|w| apart(p, w) < w.2 + CAR);
        let spare = |p: DVec2, w: &Way| {
            let straight = w.2 < HALF + SLIGHT;
            apart(p, w) - w.2 - if straight { TIGHT } else { CAR }
        };
        let count = ((curb.len() - 14.0) / STALL).max(0.0) as usize;
        (0..count)
            .map(|k| {
                // On a bend, the ends of a car stand off the curb's line.
                let (p, t) = curb.at(stall(k));
                let car = [0.0, 2.4, 4.8].map(|back| p.truncate() - t * back);
                let spares = car
                    .iter()
                    .flat_map(|p| ways.iter().map(move |w| spare(*p, w)));
                let least = spares.fold(f64::INFINITY, f64::min);
                let fits = least >= 0.0 && !car.into_iter().any(on_track);
                fits.then_some(WIDEST + least)
            })
            .collect()
    }
}

/// How many of the spaces along a curb are full.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fill {
    /// Share of the spaces, at noon on a weekday.
    noon: f64,
    /// Share of the cars whose drivers work, shop, or visit there.  The others
    /// belong to residents.
    visitors: f64,
}

/// Cars at the curb as a multiple of noon on a weekday, from midnight on.
#[derive(Deserialize)]
struct Hours {
    weekday: [f64; 24],
    weekend: [f64; 24],
}

#[derive(Deserialize)]
struct HoursFile {
    residents: Hours,
    visitors: Hours,
}

static HOURS: LazyLock<Option<HoursFile>> = LazyLock::new(|| {
    let file = assets::load("traffic/parking.toml");
    file.inspect_err(|e| tracing::warn!("no hours of parking: {e:#}"))
        .ok()
});

impl Fill {
    /// Share of full spaces at an hour of the day.
    fn at(&self, hour: f64, weekday: bool) -> f64 {
        let Some(h) = &*HOURS else {
            return self.noon;
        };
        let level = |h: &Hours| {
            let day = if weekday { &h.weekday } else { &h.weekend };
            let i = hour.rem_euclid(24.0);
            let (a, b) = (i as usize % 24, (i as usize + 1) % 24);
            day[a] + (day[b] - day[a]) * i.fract()
        };
        let of = level(&h.residents) * (1.0 - self.visitors) + level(&h.visitors) * self.visitors;
        (self.noon * of).min(0.95)
    }
}

/// A stretch of street in `assets/traffic/parked.csv`.
struct Stretch {
    middle: DVec2,
    along: DVec2,
    half: f64,
    /// Left and right as seen along the stretch.
    full: [Fill; 2],
}

static STRETCHES: LazyLock<FxHashMap<(i32, i32), Vec<Stretch>>> = LazyLock::new(|| {
    let mut cells: FxHashMap<_, Vec<_>> = FxHashMap::default();
    let rows = include_str!("../../../assets/traffic/parked.csv");
    for l in rows.lines().skip(1) {
        let v: Vec<f64> = l.split(',').filter_map(|v| v.parse().ok()).collect();
        let [lat, lon, heading, length, left, right, visitors, _] = v[..] else {
            tracing::warn!("not a stretch of curb: {l}");
            continue;
        };
        let middle = geo::project(lat, lon);
        let fill = |percent: f64| Fill {
            noon: percent / 100.0,
            visitors: visitors / 100.0,
        };
        let (east, north) = heading.to_radians().sin_cos();
        cells.entry(cell(middle)).or_default().push(Stretch {
            middle,
            along: DVec2::new(east, north),
            half: length / 2.0,
            full: [fill(left), fill(right)],
        });
    }
    cells
});

/// How full the right and the left curb are, going in the direction `t` at `p`.
fn counted(p: DVec2, t: DVec2) -> Option<[Fill; 2]> {
    /// Meters between the lines of a street in the survey and on the map.
    const ASIDE: f64 = 9.0;
    let (x, y) = cell(p);
    let near = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j)));
    let found = near
        .filter_map(|c| STRETCHES.get(&c))
        .flatten()
        .filter_map(|s| {
            let d = p - s.middle;
            let aside = d.perp_dot(s.along).abs();
            let past = (d.dot(s.along).abs() - s.half).max(0.0);
            let same = s.along.dot(t).abs() > 0.9 && aside < ASIDE && past < 30.0;
            same.then_some((aside + past, s))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    found.map(|(_, s)| {
        let [left, right] = s.full;
        if s.along.dot(t) > 0.0 {
            [right, left]
        } else {
            [left, right]
        }
    })
}

/// How full the right and the left curb of a road are.
pub(crate) fn fill(e: &RoadEdge, forward: bool) -> [Fill; 2] {
    let line = Line::new(e.points.iter().map(|p| DVec3::from(p.map(f64::from))));
    // The table has only the near end of a long side street.
    let row = [0.5, 0.1, 0.9].into_iter().find_map(|f| {
        let (p, t) = line.at(line.len() * f);
        counted(p.truncate(), if forward { t } else { -t })
    });
    row.unwrap_or_else(|| {
        let homes = e.class >= RoadClass::Residential;
        let usual = Fill {
            noon: if homes { 0.14 } else { 0.0 },
            visitors: 0.0,
        };
        // The left side of a one-way road is often a median.
        [usual, Fill::default()]
    })
}

/// Parking lanes of a street, the right one first, with the first number of
/// their spaces.
pub(crate) fn curbs(s: &Street) -> impl Iterator<Item = (usize, &Line, Fill)> {
    let parks = s.class > RoadClass::Trunk && s.class != RoadClass::Busway && !s.link;
    let lanes = [&s.parking, &s.left_parking].into_iter().enumerate();
    lanes.filter_map(move |(i, l)| {
        let l = l.as_ref().filter(|_| parks)?;
        Some((i * LEFT, l, s.full[i]))
    })
}

/// A space along a curb.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    /// Middle of the front of a car, and the way which the car faces.
    pub front: DVec3,
    pub facing: DVec2,
    road: Road,
    k: usize,
    full: Fill,
    /// Meters from the middle which the car may take up to either side.
    room: f64,
}

/// Who stands in a space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occupant {
    pub kind: Kind,
    pub look: u32,
    /// Meters to the left of the middle of the space.
    pub aside: f64,
    /// Radians to the left of the curb's direction.
    pub turn: f64,
    /// Seconds of the service day.
    pub(crate) until: f64,
}

/// Finds the spaces along streets.
pub struct Curbs {
    graph: Arc<RoadGraph>,
    rides: Rides,
    stops: FxHashMap<(i32, i32), Vec<DVec2>>,
}

impl Curbs {
    pub fn new(graph: Arc<RoadGraph>, net: &Network) -> Self {
        let mut stops: FxHashMap<(i32, i32), Vec<DVec2>> = FxHashMap::default();
        for s in &net.stops {
            let p = xy(s.pos);
            stops.entry(cell(p)).or_default().push(p);
        }
        Self {
            rides: Rides::new(&graph, net),
            graph,
            stops,
        }
    }

    /// Tells of a point in a box whether every bus on a route passes at least
    /// `reach` meters away.
    pub fn off_routes(
        &self,
        net: &Network,
        low: DVec2,
        high: DVec2,
        reach: f64,
    ) -> impl Fn(DVec2) -> bool + use<> {
        let cell = |p: DVec2| (p / 16.0).floor().as_ivec2();
        let mut near: FxHashMap<IVec2, Vec<Way>> = FxHashMap::default();
        for w in self.rides.ways(net, low - 15.0, high + 15.0, 12.0) {
            let (a, b, room) = (w.0, w.0 + w.1, w.2 + reach);
            let (from, to) = (cell(a.min(b) - room), cell(a.max(b) + room));
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    near.entry(IVec2::new(x, y)).or_default().push(w);
                }
            }
        }
        move |p| {
            let mut ways = near.get(&cell(p)).into_iter().flatten();
            ways.all(|w| apart(p, w) >= w.2 + reach)
        }
    }

    /// Every space in a box, given the roads which run there.
    pub fn spaces(&self, net: &Network, edges: &[EdgeIx], low: DVec2, high: DVec2) -> Vec<Space> {
        let mut streets = Streets::new(self.graph.clone());
        let (a, b) = (cell(low - STOP), cell(high + STOP));
        let stops: Vec<DVec2> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.stops.get(&c))
            .flatten()
            .copied()
            .collect();
        let within = |p: DVec2| p.cmpge(low).all() && p.cmplt(high).all();
        let mut out = Vec::new();
        let both = |e: &EdgeIx| [true, false].map(|forward| Road::new(*e, forward));
        for road in edges.iter().flat_map(both) {
            if !street(self.graph.edges[road.edge().ix()].class) {
                continue;
            }
            let Some(s) = streets.street(road) else {
                continue;
            };
            for (first, curb, full) in curbs(&s) {
                for (k, room) in self.rides.stalls(net, curb).into_iter().enumerate() {
                    let Some(room) = room else { continue };
                    let (front, facing) = curb.at(stall(k));
                    let p = front.truncate();
                    if within(p) && stops.iter().all(|q| q.distance(p) >= STOP) {
                        out.push(Space {
                            front,
                            facing,
                            road,
                            k: first + k,
                            full,
                            room,
                        });
                    }
                }
            }
        }
        out
    }
}

impl Traffic {
    pub(crate) fn slot(&self, road: Road, k: usize) -> u64 {
        hash((self.config.seed, road, k))
    }

    /// The car in a space at this hour, wherever the player is.
    pub fn occupant(&self, s: &Space) -> Option<Occupant> {
        self.parks(self.slot(s.road, s.k), s.full, s.room)
    }

    /// The vehicle which stands for the car in a space, near the player.
    pub fn holder(&self, s: &Space) -> Option<VehicleId> {
        self.flow.parked.get(&self.slot(s.road, s.k)).copied()
    }

    pub(crate) fn parks(&self, slot: u64, full: Fill, room: f64) -> Option<Occupant> {
        let roll = (slot >> 40) as f64 / (1u64 << 24) as f64;
        let turn = ((self.time / STAY) + roll).floor();
        // The share changes only when another car may take the space.
        let full = full.at((turn - roll) * STAY / 3600.0, self.weekday());
        let mut rng: Pcg32 = self.rng((slot, turn as i64));
        if !rng.random_bool(full) {
            return None;
        }
        let kind = match rng.random::<f64>() {
            r if r < 0.36 => Kind::Sedan,
            r if r < 0.5 => Kind::Hatchback,
            r if r < 0.82 => Kind::Suv,
            r if r < 0.95 => Kind::Pickup,
            _ => Kind::Minivan,
        };
        // Drivers park with care where a bus barely passes.
        let play = (room - kind.traits().width / 2.0).max(0.0);
        Some(Occupant {
            kind,
            look: rng.random(),
            aside: ((rng.random::<f64>() - 0.4) * 0.3).clamp(-play, play),
            turn: (rng.random::<f64>() - 0.5) * 0.02,
            until: (turn + 1.0 - roll) * STAY,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn residents_park_at_night_and_visitors_by_day() {
        let curb = |visitors| Fill {
            noon: 0.4,
            visitors,
        };
        assert!(curb(0.0).at(3.0, true) > curb(0.0).at(12.0, true));
        assert!(curb(1.0).at(3.0, true) < curb(1.0).at(12.0, true));
    }

    #[test]
    fn left_and_right_follow_the_direction_of_travel() {
        // Colfax at Dayton Street: a curb to the south, and a median to the north.
        let p = geo::project(39.74010, -104.87035);
        let [right, left] = counted(p, DVec2::X).expect("a row for Colfax");
        assert!(right.noon > 0.3 && left.noon == 0.0);
        assert_eq!(counted(p, DVec2::NEG_X), Some([left, right]));
    }
}
