use std::ops::Range;

use geo::{LineString, Simplify};
use glam::{DVec2, DVec3};

/// A polyline measured in horizontal meters.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub p: Vec<DVec3>,
    pub s: Vec<f64>,
    /// Tight spots.
    pub bends: Vec<Bend>,
}

#[derive(Clone, Copy, Debug)]
pub struct Bend {
    pub s: f64,
    pub radius: f64,
    /// The same, unless the line only shifts to the side: then the radius by
    /// the heading a while before and after.
    pub overall: f64,
}

/// Curves with a greater radius slow nobody down.
const GENTLE: f64 = 400.0;
/// A line which turns less than such a curve in 50 m only shifts to the side.
const SHIFT: f64 = 200.0;
/// Meters by which drivers round off the corners of a line.
const CUT: f64 = 0.4;

impl Line {
    /// Drops repeated points.  A line always has at least two points.
    pub fn new(points: impl IntoIterator<Item = DVec3>) -> Self {
        let mut line = Self::default();
        for q in points {
            let step = line
                .p
                .last()
                .map_or(0.0, |l| l.truncate().distance(q.truncate()));
            if line.p.is_empty() || step > 0.02 {
                line.s.push(line.len() + step);
                line.p.push(q);
            }
        }
        if line.p.len() == 1 {
            line.p.push(line.p[0] + DVec3::X * 0.02);
            line.s.push(0.02);
        }
        // Stray points of a wide curve are no corners.
        let flat: LineString = line.p.iter().map(|p| (p.x, p.y)).collect();
        for k in flat.simplify_idx(CUT).windows(3) {
            let (a, s, b) = (line.s[k[0]], line.s[k[1]], line.s[k[2]]);
            let [p, q, r] = [k[0], k[1], k[2]].map(|i| line.p[i].truncate());
            let half = (angle(q - p, r - q).abs() / 2.0).min(1.5);
            let room = (s - a).min(b - s) / 2.0;
            let round = (CUT / (1.0 / half.cos() - 1.0)).min(room / half.tan());
            // A segment has the heading which the curve has at its middle.
            let middle = |s: f64| {
                let i = line.segment(s);
                (line.s[i - 1] + line.s[i]) / 2.0 + s - s.clamp(0.0, line.len())
            };
            let over = |w: f64| {
                let length = (2.0 * w).min(middle(s + w) - middle(s - w));
                length / angle(line.at(s - w).1, line.at(s + w).1).abs()
            };
            let radius = round.max(over(4.0));
            if radius < GENTLE {
                let wide = over(25.0);
                let overall = if wide > SHIFT { wide } else { radius };
                line.bends.push(Bend { s, radius, overall });
            }
        }
        line
    }

    pub fn len(&self) -> f64 {
        self.s.last().copied().unwrap_or(0.0)
    }

    fn segment(&self, s: f64) -> usize {
        self.s
            .partition_point(|&d| d <= s)
            .clamp(1, self.p.len() - 1)
    }

    /// Point and unit tangent, extended straight past either end.
    pub fn at(&self, s: f64) -> (DVec3, DVec2) {
        let i = self.segment(s);
        let d = self.p[i] - self.p[i - 1];
        let length = self.s[i] - self.s[i - 1];
        let f = (s - self.s[i - 1]) / length;
        let z = f.clamp(0.0, 1.0);
        let at = self.p[i - 1].truncate() + d.truncate() * f;
        (at.extend(self.p[i - 1].z + d.z * z), d.truncate() / length)
    }

    /// `(distance, meters to the left)` of the closest point within a range.
    pub fn project(&self, q: DVec2, within: Range<f64>) -> (f64, f64) {
        let (first, last) = (self.segment(within.start), self.segment(within.end));
        let mut best = (f64::INFINITY, within.start, 0.0);
        for i in first..=last {
            let a = self.p[i - 1].truncate();
            let d = self.p[i].truncate() - a;
            let f = ((q - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            let gap = (a + d * f).distance_squared(q);
            if gap < best.0 {
                let left = gap.sqrt().copysign(d.perp_dot(q - a));
                best = (gap, self.s[i - 1] + (self.s[i] - self.s[i - 1]) * f, left);
            }
        }
        (best.1, best.2)
    }

    /// Meters by which an axle cuts the inside of the line's bends, when an axle
    /// `base` meters ahead follows the line.
    pub fn cut_by(&self, base: f64) -> f64 {
        let ends = [-base, self.len() + base].map(|s| self.at(s).0);
        let within = self.p.iter().copied();
        let line = Line::new(
            ends[..1]
                .iter()
                .copied()
                .chain(within)
                .chain(ends[1..].iter().copied()),
        );
        let mut axle = ends[0].truncate();
        let cuts = (0..=(self.len() + base) as usize).map(|s| {
            let front = line.at(base + s as f64).0.truncate();
            axle = front + (axle - front).normalize_or_zero() * base;
            line.project(axle, 0.0..line.len()).1.abs()
        });
        cuts.fold(0.0, f64::max)
    }

    /// The part between two distances.
    pub fn cut(&self, from: f64, to: f64) -> Line {
        let to = to.max(from + 0.05);
        let inner = self
            .s
            .iter()
            .zip(&self.p)
            .filter(|(s, _)| **s > from && **s < to)
            .map(|(_, p)| *p);
        Line::new(
            std::iter::once(self.at(from).0)
                .chain(inner)
                .chain(std::iter::once(self.at(to).0)),
        )
    }
}

/// Smooth curve from one pose to another.
pub fn connect(a: DVec3, ta: DVec2, b: DVec3, tb: DVec2) -> Line {
    let d = b.truncate() - a.truncate();
    let span = d.length();
    let cross = ta.perp_dot(tb);
    // Meters to where the tangents meet; a circle's handles are 0.55 of that.
    let (u, v) = (d.perp_dot(tb) / cross, ta.perp_dot(d) / cross);
    let (ha, hb) = if cross.abs() > 0.2 && u > 0.0 && v > 0.0 && u < span * 3.0 && v < span * 3.0 {
        (u * 0.55, v * 0.55)
    } else {
        (span * 0.36, span * 0.36)
    };
    let (p0, p3) = (a.truncate(), b.truncate());
    let (p1, p2) = (p0 + ta * ha, p3 - tb * hb);
    let straight = ta.dot(tb) > 0.9995 && d.perp_dot(ta).abs() < 0.05;
    let n = if straight {
        1
    } else {
        ((span / 1.5).ceil() as usize).clamp(4, 24)
    };
    Line::new((0..=n).map(|i| {
        let t = i as f64 / n as f64;
        let r = 1.0 - t;
        let q =
            p0 * (r * r * r) + p1 * (3.0 * r * r * t) + p2 * (3.0 * r * t * t) + p3 * (t * t * t);
        q.extend(a.z + (b.z - a.z) * t)
    }))
}

/// A box seen from above.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub center: DVec2,
    /// Unit vector along the length.
    pub axis: DVec2,
    /// Half of the length and half of the width.
    pub half: DVec2,
}

impl Rect {
    /// How far the box reaches along a unit direction.
    pub fn reach(&self, d: DVec2) -> f64 {
        self.half.x * self.axis.dot(d).abs() + self.half.y * self.axis.perp_dot(d).abs()
    }

    /// Depth of the overlap, or a negative lower bound on the distance.
    pub fn overlap(&self, o: &Rect) -> f64 {
        let d = o.center - self.center;
        [self.axis, self.axis.perp(), o.axis, o.axis.perp()]
            .into_iter()
            .map(|n| self.reach(n) + o.reach(n) - d.dot(n).abs())
            .fold(f64::INFINITY, f64::min)
    }

    fn holds(&self, p: DVec2) -> bool {
        let d = p - self.center;
        d.dot(self.axis).abs() <= self.half.x && self.axis.perp_dot(d).abs() <= self.half.y
    }

    /// About where two overlapping boxes touch.
    pub fn contact(&self, o: &Rect) -> DVec2 {
        let (a, b) = (self.corners(), o.corners());
        let inside = a.iter().filter(|p| o.holds(**p));
        let inside: Vec<DVec2> = inside
            .chain(b.iter().filter(|p| self.holds(**p)))
            .copied()
            .collect();
        if inside.is_empty() {
            return o.center;
        }
        inside.iter().sum::<DVec2>() / inside.len() as f64
    }

    pub fn corners(&self) -> [DVec2; 4] {
        let (x, y) = (self.axis * self.half.x, self.axis.perp() * self.half.y);
        [
            self.center + x + y,
            self.center - x + y,
            self.center - x - y,
            self.center + x - y,
        ]
    }

    pub fn contains(&self, p: DVec2, margin: f64) -> bool {
        let d = p - self.center;
        d.dot(self.axis).abs() < self.half.x + margin
            && d.perp_dot(self.axis).abs() < self.half.y + margin
    }
}

/// Meters from a point to a segment.
pub fn apart(p: DVec2, (a, b): (DVec2, DVec2)) -> f64 {
    let d = b - a;
    let f = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (a + d * f).distance(p)
}

pub fn xy(p: [f32; 3]) -> DVec2 {
    DVec2::new(p[0] as f64, p[1] as f64)
}

pub fn angle(from: DVec2, to: DVec2) -> f64 {
    from.perp_dot(to).atan2(from.dot(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tightest(line: &Line) -> f64 {
        let radii = line.bends.iter().map(|b| b.overall);
        radii.fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn only_curves_are_tight_overall() {
        let shift = connect(DVec3::ZERO, DVec2::X, DVec3::new(20.0, 5.0, 0.0), DVec2::X);
        assert!(shift.bends.iter().any(|b| b.radius < 60.0));
        assert!(tightest(&shift) > SHIFT);

        for (radius, degrees, pieces) in
            [(40.0, 270.0_f64, 120), (40.0, 270.0, 38), (15.0, 40.0, 120)]
        {
            let turn = degrees.to_radians();
            let arc = (0..=pieces).map(|i| {
                let a = turn * i as f64 / pieces as f64;
                DVec3::new(radius * a.sin(), radius * (1.0 - a.cos()), 0.0)
            });
            let end = DVec3::new(radius * turn.sin(), radius * (1.0 - turn.cos()), 0.0);
            let on = end + DVec2::from_angle(turn).extend(0.0) * 60.0;
            let ramp = Line::new([DVec3::X * -60.0].into_iter().chain(arc).chain([on]));
            assert!(tightest(&ramp) < radius * 1.6);
            let middle = ramp.bends[ramp.bends.len() / 2].radius;
            assert!((middle / radius - 1.0).abs() < 0.1);
        }
    }

    #[test]
    fn a_long_vehicle_cuts_a_tight_corner() {
        let corner =
            |r: f64| connect(DVec3::ZERO, DVec2::X, DVec3::new(r, -r, 0.0), -DVec2::Y).cut_by(12.0);
        assert!(corner(12.0) > 3.0);
        assert!(corner(80.0) < 1.5);
    }
}
