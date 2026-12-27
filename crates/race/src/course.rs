//! Closed courses on real streets.  Positions are in meters from the start line.

use anyhow::{Context, Result, ensure};
use glam::{DVec2, Vec2};
use rtd_core::assets;
use serde::Deserialize;

/// Meters between two nodes.
const STEP: f32 = 2.0;
/// Meters along the course within which [`Course::locate`] looks.
const REACH: f32 = 24.0;

pub const IDS: [&str; 3] = ["lodo", "boulder", "broadway"];

#[derive(Deserialize)]
struct File {
    id: String,
    name: String,
    place: String,
    /// Meters from the start line to each row of pickups.
    pickups: Vec<f32>,
    /// Middle in world meters, and the meters to the left and right edge.
    points: Vec<[f64; 4]>,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    middle: Vec2,
    forward: Vec2,
    left: f32,
    right: f32,
    /// Per meter, positive to the left.
    curve: f32,
}

/// One place along the course.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub middle: Vec2,
    pub forward: Vec2,
    /// Meters from the middle to the edges.
    pub left: f32,
    pub right: f32,
    /// Per meter, positive to the left.
    pub curve: f32,
}

impl Station {
    pub fn side(&self) -> Vec2 {
        self.forward.perp()
    }

    /// A point `offset` meters to the left of the middle.
    pub fn at(&self, offset: f32) -> Vec2 {
        self.middle + self.side() * offset
    }
}

#[derive(Clone, Debug)]
pub struct Course {
    pub id: String,
    pub name: String,
    pub place: String,
    /// World meters of the start line.
    pub origin: DVec2,
    pub length: f32,
    pub pickups: Vec<f32>,
    step: f32,
    nodes: Vec<Node>,
}

impl Course {
    pub fn load(id: &str) -> Result<Self> {
        ensure!(IDS.contains(&id), "no course is called {id}");
        Self::new(assets::load(&format!("race/{id}.toml"))?).with_context(|| id.to_owned())
    }

    fn new(file: File) -> Result<Self> {
        let n = file.points.len();
        ensure!(n >= 8, "too few points");
        let origin = DVec2::new(file.points[0][0], file.points[0][1]);
        let points: Vec<Vec2> = file
            .points
            .iter()
            .map(|p| (DVec2::new(p[0], p[1]) - origin).as_vec2())
            .collect();
        let mut fine = Vec::new();
        for i in 0..n {
            let [a, b, c, d] = [n - 1, 0, 1, 2].map(|k| points[(i + k) % n]);
            let (from, to) = (file.points[i], file.points[(i + 1) % n]);
            for k in 0..16 {
                let t = k as f32 / 16.0;
                let side = |j: usize| from[j] as f32 + (to[j] - from[j]) as f32 * t;
                fine.push((spline(a, b, c, d, t), side(2), side(3)));
            }
        }
        let mut at = vec![0.0];
        for i in 0..fine.len() {
            at.push(at[i] + fine[i].0.distance(fine[(i + 1) % fine.len()].0));
        }
        let length = at[fine.len()];
        let count = (length / STEP).round() as usize;
        let step = length / count as f32;
        let mut k = 0;
        let mut nodes: Vec<Node> = (0..count)
            .map(|i| {
                let s = i as f32 * step;
                while at[k + 1] < s {
                    k += 1;
                }
                let t = (s - at[k]) / (at[k + 1] - at[k]).max(1e-6);
                let (p, q) = (fine[k], fine[(k + 1) % fine.len()]);
                Node {
                    middle: p.0.lerp(q.0, t),
                    forward: Vec2::X,
                    left: p.1 + (q.1 - p.1) * t,
                    right: p.2 + (q.2 - p.2) * t,
                    curve: 0.0,
                }
            })
            .collect();
        for i in 0..count {
            let (a, b) = ((i + count - 1) % count, (i + 1) % count);
            nodes[i].forward = (nodes[b].middle - nodes[a].middle).normalize_or(Vec2::X);
        }
        for i in 0..count {
            let (a, b) = ((i + count - 1) % count, (i + 1) % count);
            nodes[i].curve = nodes[a].forward.angle_to(nodes[b].forward) / (2.0 * step);
        }
        for n in &nodes {
            let room = 1.0 - n.curve * if n.curve > 0.0 { n.left } else { -n.right };
            ensure!(room > 0.1, "the inner edge crosses itself at {}", n.middle);
            ensure!(n.left > 2.0 && n.right > 2.0, "too narrow at {}", n.middle);
        }
        Ok(Self {
            id: file.id,
            name: file.name,
            place: file.place,
            origin,
            length,
            pickups: file.pickups,
            step,
            nodes,
        })
    }

    /// The place `along` meters from the start line, over any number of laps.
    pub fn station(&self, along: f32) -> Station {
        let x = along.rem_euclid(self.length) / self.step;
        let i = x as usize % self.nodes.len();
        let t = (x - x.floor()).clamp(0.0, 1.0);
        let (a, b) = (&self.nodes[i], &self.nodes[(i + 1) % self.nodes.len()]);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Station {
            middle: a.middle.lerp(b.middle, t),
            forward: a.forward.lerp(b.forward, t).normalize_or(a.forward),
            left: mix(a.left, b.left),
            right: mix(a.right, b.right),
            curve: mix(a.curve, b.curve),
        }
    }

    /// Meters along the course beside `p`, and meters to the left of the
    /// middle.  Looks only near `along`, so that streets which cross or run side
    /// by side stay apart.
    pub fn locate(&self, p: Vec2, along: f32) -> (f32, f32) {
        let n = self.nodes.len() as i64;
        let from = ((along - REACH) / self.step).floor() as i64;
        let count = (2.0 * REACH / self.step).ceil() as i64;
        let mut best = (f32::INFINITY, along, 0.0);
        for i in from..=from + count {
            let a = self.nodes[i.rem_euclid(n) as usize].middle;
            let b = self.nodes[(i + 1).rem_euclid(n) as usize].middle;
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let off = p - a - ab * t;
            let far = off.length_squared();
            if far < best.0 {
                let left = ab.perp_dot(p - a) / ab.length().max(1e-3);
                let offset = off.length().copysign(left);
                best = (far, (i as f32 + t) * self.step, offset);
            }
        }
        (best.1, best.2)
    }

    /// Changes with anything which moves a wall.
    pub fn fingerprint(&self) -> u64 {
        let mut sum = 0xcbf2_9ce4_8422_2325_u64;
        let mut add = |v: f32| {
            sum = (sum ^ u64::from(v.to_bits())).wrapping_mul(0x0000_0100_0000_01b3);
        };
        for n in &self.nodes {
            [n.middle.x, n.middle.y, n.left, n.right]
                .into_iter()
                .for_each(&mut add);
        }
        self.pickups.iter().copied().for_each(add);
        sum
    }

    /// Where bus `place` waits for the start, first place first: the center, the
    /// heading, and meters along the course.
    pub fn grid(&self, place: usize) -> (Vec2, f32, f32) {
        let along = -(9.0 + 10.0 * place as f32);
        let s = self.station(along);
        let side = if place.is_multiple_of(2) { 0.42 } else { -0.42 };
        let offset = side * if side > 0.0 { s.left } else { s.right };
        (s.at(offset), s.forward.to_angle(), along)
    }
}

fn spline(a: Vec2, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (b * 2.0
        + (c - a) * t
        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
        + (b * 3.0 - a - c * 3.0 + d) * t3)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two straights of 300 m and two bends with a radius of 40 m.
    pub fn oval() -> Course {
        let mut points = Vec::new();
        let mut add = |x: f64, y: f64| points.push([x, y, 7.0, 7.0]);
        (0..30).for_each(|i| add(f64::from(i) * 10.0 - 150.0, 0.0));
        for i in 0..13 {
            let a = f64::from(i) / 13.0 * std::f64::consts::PI;
            add(150.0 + a.sin() * 40.0, 40.0 - a.cos() * 40.0);
        }
        (0..30).for_each(|i| add(150.0 - f64::from(i) * 10.0, 80.0));
        for i in 0..13 {
            let a = f64::from(i) / 13.0 * std::f64::consts::PI;
            add(-150.0 - a.sin() * 40.0, 40.0 + a.cos() * 40.0);
        }
        Course::new(File {
            id: "oval".into(),
            name: "Oval".into(),
            place: String::new(),
            pickups: vec![200.0],
            points,
        })
        .unwrap()
    }

    #[test]
    fn places_survive_the_way_there_and_back() {
        let c = oval();
        assert!((c.length - (600.0 + 80.0 * std::f32::consts::PI)).abs() < 3.0);
        for s in [3.0, 299.0, 340.0, 700.0, c.length - 1.0] {
            let (along, offset) = c.locate(c.station(s).at(-3.0), s + 5.0);
            assert!((along - s).abs() < 0.3 && (offset + 3.0).abs() < 0.2);
        }
        // Beyond the line, meters go on.
        let (along, _) = c.locate(c.station(2.0).middle, c.length - 3.0);
        assert!((along - c.length - 2.0).abs() < 0.3);
    }

    #[test]
    fn every_course_loads() {
        for id in IDS {
            let c = Course::load(id).unwrap();
            assert_eq!(c.id, id);
            assert!(c.pickups.iter().all(|&s| s > 0.0 && s < c.length));
        }
    }
}
