//! Which mapped solids leave the way of a bus open.

use glam::DVec2;
use rtd_world::{Obstacle, ObstacleKind};

/// Room beside the body for the normal drift of a bus, in meters.
const DRIFT: f64 = 0.6;
/// Pieces of one barrier end this close to each other, in meters.
const JOINT: f64 = 0.5;

/// Drops what stands on the way, where the map must be wrong.  `way` lists
/// points of the bus line, each with the space which the body needs to either
/// side.  Mapped lines, poles, and buildings also need `spare`.
///
/// The rest of a barrier goes, too, until clear of a drifting bus, which would
/// otherwise meet the open end head-on.
pub fn open_way(found: &mut Vec<Obstacle>, way: &[(DVec2, f64)], spare: f64) {
    let gap = |o: &Obstacle| {
        let gaps = way.iter().map(|&(p, side)| apart(o, p) - side);
        gaps.fold(f64::INFINITY, f64::min)
    };
    let mut open = Vec::new();
    let mut tight = Vec::new();
    found.retain(|o| {
        let gap = gap(o);
        let least = match o.kind {
            ObstacleKind::Barrier | ObstacleKind::Slope => 0.0,
            _ => spare,
        };
        if gap < least {
            open.push(*o);
        } else if gap < DRIFT && o.a != o.b {
            tight.push(*o);
        } else {
            return true;
        }
        false
    });
    while let Some(gone) = open.pop() {
        for o in tight.extract_if(.., |o| joined(o, &gone)) {
            open.push(o);
        }
    }
    found.append(&mut tight);
}

fn joined(a: &Obstacle, b: &Obstacle) -> bool {
    let touch = |a: &Obstacle, b: &Obstacle| apart(a, b.a).min(apart(a, b.b)) < JOINT + b.radius;
    a.kind == b.kind && (touch(a, b) || touch(b, a))
}

/// Meters from `p` to the face.
fn apart(o: &Obstacle, p: DVec2) -> f64 {
    let d = o.b - o.a;
    let f = ((p - o.a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (o.a + d * f).distance(p) - o.radius
}

#[cfg(test)]
mod tests {
    use super::*;

    fn barrier(a: [f64; 2], b: [f64; 2]) -> Obstacle {
        Obstacle {
            a: a.into(),
            b: b.into(),
            radius: 0.14,
            z: (0.0, 0.9),
            kind: ObstacleKind::Barrier,
        }
    }

    #[test]
    fn a_barrier_across_the_way_opens_until_clear_of_the_bus() {
        let way: Vec<_> = (-20..=20)
            .map(|x| (DVec2::new(x.into(), 0.0), 1.3))
            .collect();
        let across = barrier([0.0, 0.0], [0.0, 1.0]);
        let edge = barrier([0.0, 1.5], [0.0, 5.0]);
        let far = barrier([0.0, 5.0], [20.0, 5.0]);
        // Close beside the lane, and part of another barrier.
        let beside = barrier([10.0, -1.6], [20.0, -1.6]);
        let mut found = vec![far, beside, edge, across];
        open_way(&mut found, &way, 0.45);
        assert_eq!(found, [far, beside]);
    }
}
