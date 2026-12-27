//! Lanes of the garages, and the ways which buses take through the yards,
//! from `assets/network/garages.toml`.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use anyhow::Result;
use glam::DVec2;
use serde::Deserialize;

use crate::vehicle::VehicleClass;

#[derive(Clone, Debug)]
pub struct Garage {
    /// As in `assets/service/divisions.toml`.
    pub id: String,
    /// Corners of the walls, counterclockwise.  Without walls, all lanes are
    /// outdoors.
    pub hall: Vec<DVec2>,
    /// Corners of the lot for the garage's vehicles alone, counterclockwise.
    pub yard: Vec<DVec2>,
    /// Elevation.
    pub floor: f64,
    /// Openings in the walls, with the hall at the left.
    pub doors: Vec<[DVec2; 2]>,
    pub rows: Vec<Row>,
    /// The ways through the yard, without the turns into the lanes.
    pub ways: Vec<Vec<DVec2>>,
    /// Vehicles which always stand in the yard, by the name of the model.
    pub vans: Vec<(String, Van)>,
    /// Lamp posts in the yard.
    pub lamps: Vec<DVec2>,
}

#[derive(Clone, Copy, Debug)]
pub struct Van {
    pub middle: DVec2,
    /// The way the van faces.
    pub along: DVec2,
}

/// Corners, each with the radius of the turn.
type Way = Vec<(DVec2, f64)>;

/// Lanes beside each other for one kind of bus.
#[derive(Clone, Debug)]
pub struct Row {
    /// First and last number.
    pub lanes: [u8; 2],
    pub holds: Vec<VehicleClass>,
    /// The way the buses face.
    pub along: DVec2,
    /// Of the longest bus which fits a spot, in meters.
    pub length: f64,
    pub spots: u8,
    /// Lanes which a long bus can turn into while others stand beside.
    pub starts: Vec<u8>,
    /// The turn into a lane goes this far past the lane, and joins the lane
    /// this far from the aisle, with the last radius.
    swing: Option<[f64; 3]>,
    /// Middle of the front bumper of the first bus in the first lane.
    front: DVec2,
    step: DVec2,
    /// Lanes before the first column, lanes from column to column, and the
    /// meters which a column takes.
    bays: Option<(u8, u8, f64)>,
    gap: f64,
    /// Spots before an aisle across the lanes, and the meters which it takes.
    aisle: Option<(u8, f64)>,
    out: Way,
    home: Way,
}

/// A place for one bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub lane: u8,
    /// Counts from the front of the lane.
    pub place: u8,
    /// Middle of the front bumper.
    pub front: DVec2,
    pub along: DVec2,
}

impl Row {
    fn front(&self, lane: u8) -> DVec2 {
        let n = lane - self.lanes[0];
        let wide = self.bays.map_or(0.0, |(first, each, extra)| {
            let columns = (n + each).saturating_sub(first) / each;
            f64::from(columns) * extra
        });
        self.front + self.step * f64::from(n) + self.step.normalize() * wide
    }

    pub fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        let lanes = self.lanes[0]..=self.lanes[1];
        lanes.flat_map(move |l| (0..self.spots).filter_map(move |place| self.spot(l, place)))
    }

    pub fn spot(&self, lane: u8, place: u8) -> Option<Spot> {
        let known = (self.lanes[0]..=self.lanes[1]).contains(&lane) && place < self.spots;
        known.then(|| Spot {
            lane,
            place,
            front: self.front(lane) - self.along * self.back(place),
            along: self.along,
        })
    }

    /// Meters from the first spot of a lane to another.
    fn back(&self, place: u8) -> f64 {
        let aisle = self.aisle.filter(|a| place >= a.0).map_or(0.0, |a| a.1);
        (self.length + self.gap) * f64::from(place) + aisle
    }

    /// Paint on both sides of each lane outdoors, from the open end.
    pub fn lines(&self) -> impl Iterator<Item = [DVec2; 2]> + '_ {
        /// Meters from the front bumper to the line, and of the line.
        const BEHIND: f64 = 1.4;
        const LONG: f64 = 10.6;
        let count = self.lanes[1] - self.lanes[0] + 1;
        (0..=count).map(move |n| {
            let front = self.front + self.step * (f64::from(n) - 0.5) - self.along * BEHIND;
            [front, front - self.along * LONG]
        })
    }

    /// Meters from lane to lane.
    pub fn width(&self) -> f64 {
        self.step.dot(self.along.perp()).abs()
    }

    /// Whether `p` lies in a lane.
    fn covers(&self, p: DVec2) -> bool {
        let deep = self.back(self.spots);
        let across = self.along.perp();
        let pitch = self.step.dot(across);
        let d = p - self.front;
        let lane = d.dot(across) / pitch;
        let last = (self.front(self.lanes[1]) - self.front).dot(across) / pitch;
        // Lanes may start one behind the other.
        let ahead = (d - self.step * lane).dot(self.along);
        (-0.5..=last + 0.5).contains(&lane) && (-deep..=2.0).contains(&ahead)
    }
}

impl Garage {
    pub fn row(&self, lane: u8) -> Option<&Row> {
        let mut rows = self.rows.iter();
        rows.find(|r| (r.lanes[0]..=r.lanes[1]).contains(&lane))
    }

    /// Lanes for a kind of bus, best first.
    pub fn lanes(&self, class: VehicleClass, length: f64) -> Vec<u8> {
        let mut rows: Vec<(usize, &Row)> = self
            .rows
            .iter()
            .filter(|r| length < r.length + r.gap)
            .filter_map(|r| Some((r.holds.iter().position(|c| *c == class)?, r)))
            .collect();
        rows.sort_by_key(|r| r.0);
        let lanes = rows.into_iter().flat_map(|(_, r)| r.lanes[0]..=r.lanes[1]);
        lanes.collect()
    }

    /// Those of the lanes for a kind of bus where a shift can start and end.
    pub fn starts(&self, class: VehicleClass, length: f64) -> Vec<u8> {
        let mut lanes = self.lanes(class, length);
        lanes.retain(|l| self.row(*l).is_some_and(|r| r.starts.contains(l)));
        lanes
    }

    /// Whether `p` lies in one of the lanes.
    pub fn parks(&self, p: DVec2) -> bool {
        self.rows.iter().any(|r| r.covers(p))
    }

    /// Whether `p` lies between the walls.
    pub fn indoors(&self, p: DVec2) -> bool {
        contains(&self.hall, p)
    }

    /// Whether `p` lies in the lot for the garage's vehicles.
    pub fn reserves(&self, p: DVec2) -> bool {
        contains(&self.yard, p)
    }

    /// Whether `p` lies in the hall, or in a lane outdoors.
    pub fn within(&self, p: DVec2) -> bool {
        self.indoors(p) || self.parks(p)
    }

    /// From `behind` meters behind the front of a lane to the gate.
    pub fn way_out(&self, lane: u8, behind: f64) -> Option<Vec<DVec2>> {
        let row = self.row(lane)?;
        let front = row.front(lane);
        let [(a, turn), (b, _), ..] = row.out[..] else {
            return None;
        };
        let corner = meet(front, row.along, a, b)?;
        let mut way = vec![(front - row.along * behind, 0.0), (corner, turn)];
        way.extend(&row.out[1..]);
        Some(bend(&way))
    }

    /// From the gate to the front of a lane.
    pub fn way_home(&self, lane: u8) -> Option<Vec<DVec2>> {
        let row = self.row(lane)?;
        let front = row.front(lane);
        let [.., (a, _), (b, turn)] = row.home[..] else {
            return None;
        };
        let corner = meet(front, row.along, a, b)?;
        let mut way = row.home[..row.home.len() - 1].to_vec();
        match row.swing {
            Some([past, back, radius]) => way.extend([
                (corner + (b - a).normalize() * past, turn),
                (corner + row.along * back, radius),
            ]),
            None => way.push((corner, turn)),
        }
        way.push((front, 0.0));
        Some(bend(&way))
    }
}

fn contains(ring: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// Where the line from `p` along `d` meets the line through `a` and `b`.
fn meet(p: DVec2, d: DVec2, a: DVec2, b: DVec2) -> Option<DVec2> {
    let e = b - a;
    let det = d.perp_dot(e);
    (det.abs() > 1e-6).then(|| p + d * ((a - p).perp_dot(e) / det))
}

/// Rounds the corners of a line.  Shorter legs get tighter turns.
fn bend(corners: &[(DVec2, f64)]) -> Vec<DVec2> {
    /// Meters between points of an arc.
    const STEP: f64 = 0.8;
    let mut out = vec![corners[0].0];
    for w in corners.windows(3) {
        let [(a, _), (b, radius), (c, _)] = [w[0], w[1], w[2]];
        let (u, v) = ((b - a).normalize_or_zero(), (c - b).normalize_or_zero());
        let turn = u.angle_to(v);
        if turn.abs() < 1e-3 {
            continue;
        }
        let half = (turn.abs() / 2.0).tan();
        let short = b.distance(out[out.len() - 1]).min(b.distance(c));
        let radius = radius.min(short / half);
        let from = b - u * radius * half;
        let side = u.perp() * turn.signum() * radius;
        let center = from + side;
        let n = (radius * turn.abs() / STEP).ceil().max(1.0) as usize;
        let arc = |i: usize| {
            let angle = DVec2::from_angle(turn * i as f64 / n as f64);
            center - angle.rotate(side)
        };
        out.extend((0..=n).map(arc));
    }
    out.push(corners[corners.len() - 1].0);
    out
}

#[derive(Deserialize)]
struct File {
    garage: Vec<RawGarage>,
}

#[derive(Deserialize)]
struct RawGarage {
    id: String,
    #[serde(default)]
    hall: Vec<DVec2>,
    #[serde(default)]
    yard: Vec<DVec2>,
    floor: f64,
    #[serde(default)]
    doors: Vec<[f64; 4]>,
    row: Vec<RawRow>,
    #[serde(default)]
    ways: HashMap<String, Vec<[f64; 3]>>,
    #[serde(default)]
    vans: BTreeMap<String, Vec<[f64; 3]>>,
    #[serde(default)]
    lamps: Vec<DVec2>,
}

#[derive(Deserialize)]
struct RawRow {
    lanes: [u8; 2],
    holds: Vec<VehicleClass>,
    front: DVec2,
    step: DVec2,
    bays: Option<(u8, u8, f64)>,
    heading: f64,
    length: f64,
    gap: f64,
    spots: u8,
    aisle: Option<(u8, f64)>,
    starts: Vec<u8>,
    swing: Option<[f64; 3]>,
    /// Names of the ways out and home.
    ways: Option<[String; 2]>,
}

fn load() -> Result<Vec<Garage>> {
    let file: File = crate::assets::load("network/garages.toml")?;
    let garage = |g: RawGarage| {
        let ways = g.ways;
        let way = |name: &str| -> Way {
            let corner = |[x, y, radius]: &[f64; 3]| (DVec2::new(*x, *y), *radius);
            ways.get(name).into_iter().flatten().map(corner).collect()
        };
        Garage {
            id: g.id,
            hall: g.hall,
            yard: g.yard,
            lamps: g.lamps,
            vans: g
                .vans
                .into_iter()
                .flat_map(|(model, spots)| {
                    spots.into_iter().map(move |[x, y, heading]| {
                        let h = heading.to_radians();
                        let van = Van {
                            middle: DVec2::new(x, y),
                            along: DVec2::new(h.sin(), h.cos()),
                        };
                        (model.clone(), van)
                    })
                })
                .collect(),
            floor: g.floor,
            doors: g
                .doors
                .into_iter()
                .map(|[a, b, c, d]| [DVec2::new(a, b), DVec2::new(c, d)])
                .collect(),
            ways: ways.keys().map(|n| bend(&way(n))).collect(),
            rows: g
                .row
                .into_iter()
                .map(|r| {
                    let h = r.heading.to_radians();
                    let names = r.ways.unwrap_or_else(|| ["out", "home"].map(String::from));
                    let [out, home] = names.map(|n| way(&n));
                    Row {
                        lanes: r.lanes,
                        holds: r.holds,
                        along: DVec2::new(h.sin(), h.cos()),
                        length: r.length,
                        spots: r.spots,
                        starts: r.starts,
                        swing: r.swing,
                        front: r.front,
                        step: r.step,
                        bays: r.bays,
                        gap: r.gap,
                        aisle: r.aisle,
                        out,
                        home,
                    }
                })
                .collect(),
        }
    };
    Ok(file.garage.into_iter().map(garage).collect())
}

/// The garages with known lanes.
pub fn garages() -> &'static [Garage] {
    static GARAGES: LazyLock<Vec<Garage>> =
        LazyLock::new(|| load().expect("assets/network/garages.toml is in the program"));
    &GARAGES
}

pub fn garage(id: &str) -> Option<&'static Garage> {
    garages().iter().find(|g| g.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(r: &Row) -> impl Iterator<Item = Spot> + '_ {
        r.starts.iter().map(|l| r.spot(*l, 0).unwrap())
    }

    /// Middle of the rear axle of the longest bus while the front follows `way`.
    fn trail(way: &[DVec2]) -> Vec<DVec2> {
        const BASE: f64 = 10.0;
        let mut rear = way[0] - (way[1] - way[0]).normalize() * BASE;
        let mut out = Vec::new();
        for w in way.windows(2) {
            let n = (w[0].distance(w[1]) / 0.25).ceil().max(1.0) as usize;
            for i in 1..=n {
                let front = w[0].lerp(w[1], i as f64 / n as f64);
                rear = front - (front - rear).normalize() * BASE;
                out.push(rear);
            }
        }
        out
    }

    #[test]
    fn every_lane_leads_to_the_gate_and_back_clear_of_the_walls() {
        /// Half of a bus, with room for the mirrors.
        const HALF: f64 = 1.6;
        for g in garages() {
            for spot in g.rows.iter().flat_map(starts) {
                let out = g.way_out(spot.lane, 15.0).unwrap();
                let home = g.way_home(spot.lane).unwrap();
                assert!(home.last().unwrap().distance(spot.front) < 1e-6);
                assert!(g.parks(spot.front));
                for way in [out, home] {
                    for p in trail(&way).into_iter().chain(way) {
                        for (i, &a) in g.hall.iter().enumerate() {
                            let b = g.hall[(i + 1) % g.hall.len()];
                            let open = g.doors.iter().any(|d| {
                                // The door's jambs are walls again.
                                let on =
                                    |q: DVec2| (q - a).perp_dot(b - a).abs() < 0.1 * a.distance(b);
                                on(d[0]) && on(d[1])
                            });
                            let d = b - a;
                            let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                            let gap = (a + d * t).distance(p);
                            assert!(open || gap > HALF, "{} lane {}: {p}", g.id, spot.lane);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn columns_push_the_lanes_after_them_aside() {
        let g = garage("east-metro").unwrap();
        let row = g.row(1).unwrap();
        let at = |lane| row.spot(lane, 0).unwrap().front;
        let gaps = [2, 3, 4, 5, 6, 7].map(|l| at(l).distance(at(l - 1)) - row.width());
        let wide = gaps.map(|gap| gap > 0.3);
        assert_eq!(wide, [false, true, false, false, false, true]);
        assert!(row.covers(at(row.lanes[1])));
    }

    #[test]
    fn corners_turn_with_the_given_radius() {
        let corner = |x, y, r| (DVec2::new(x, y), r);
        let way = bend(&[
            corner(0.0, 0.0, 0.0),
            corner(20.0, 0.0, 10.0),
            corner(20.0, 20.0, 0.0),
        ]);
        let center = DVec2::new(10.0, 10.0);
        let arc = &way[1..way.len() - 1];
        assert!(arc.iter().all(|p| (p.distance(center) - 10.0).abs() < 1e-6));
        assert!(arc[0].distance(DVec2::new(10.0, 0.0)) < 1e-6);
        assert!(arc[arc.len() - 1].distance(DVec2::new(20.0, 10.0)) < 1e-6);
    }
}
