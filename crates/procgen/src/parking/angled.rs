//! Stalls at an angle to the curb, in the lanes which carry `ANGLED`.

use glam::DVec2;
use rtd_core::world::{EdgeIx, NodeIx, RoadEdge, RoadGraph};
use rtd_world::surface::ribbon::{Drift, continuation, cumulative, travel, xy};

use crate::streets::Streets;

/// Between the curb and a line, in radians.
const ANGLE: f64 = 50.0_f64.to_radians();
/// Meters along the curb for each stall, usually and at least.
const PITCH: f64 = 3.6;
const LEAST: f64 = 3.2;
/// Narrowest lane with room for a car at an angle, in meters.
const DEPTH: f64 = 3.4;
/// Meters between a stall and the curb of a street which crosses.
const CORNER: f32 = 4.0;
/// Meters from the curb, along the car, back to the middle of the car.
const BACK: f64 = 2.05;

#[derive(Default)]
pub struct Row {
    /// From the open end to the curb.
    pub lines: Vec<[DVec2; 2]>,
    /// Middle of each stall's car, and the way which the car faces.
    pub cars: Vec<(DVec2, DVec2)>,
}

/// Where the lines of a stretch meet the curb, in meters along the travel, given
/// how far a line leans forward.  A stretch which goes on beyond an end is full
/// up to that end.
fn places(from: f64, to: f64, lean: f64, on: bool) -> Vec<f64> {
    let first = if on { from } else { from + lean };
    let long = to - first;
    let mut count = (long / PITCH).round();
    if count > 0.0 && long / count < LEAST {
        count -= 1.0;
    }
    if count < 1.0 {
        return vec![];
    }
    let pitch = long / count;
    (0..=count as u32)
        .map(|k| first + pitch * f64::from(k))
        .collect()
}

/// The stalls along a road, in world meters.
pub fn row(g: &RoadGraph, ix: EdgeIx, streets: &Streets) -> Row {
    const STEP: f64 = 0.5;
    let e = &g.edges[ix.ix()];
    let mut out = Row::default();
    if !e.lanes.iter().any(|l| l.angled()) {
        return out;
    }
    let line: Vec<DVec2> = e.points.iter().map(|p| xy(*p)).collect();
    let along = cumulative(&line);
    let len = along[along.len() - 1];
    let drift = Drift::new(g, ix);
    // A point `x` meters to the right of the line, and the line's direction.
    let at = |s: f64, x: f64| {
        let i = along.partition_point(|&d| d < s).clamp(1, line.len() - 1);
        let t = (line[i] - line[i - 1]).normalize_or(DVec2::X);
        (line[i - 1] + t * (s - along[i - 1]) - t.perp() * x, t)
    };
    for (i, lane) in e.lanes.iter().enumerate().filter(|(_, l)| l.angled()) {
        let left = e.lanes[i + 1..].iter().any(|l| travel(l.kind));
        // Offsets of the open side and of the curb.
        let sides = |s: f64| {
            let (a, b) = drift.sides(e, i, s.clamp(0.0, len));
            if left { (b, a) } else { (a, b) }
        };
        let deep = |s: f64| (sides(s).1 - sides(s).0).abs();
        let free = |s: f64| {
            let (open, curb) = sides(s);
            let (p, t) = at(s, f64::midpoint(open, curb));
            let near = streets.crossing(p.as_vec2(), t.as_vec2(), CORNER);
            deep(s) > DEPTH && near.is_none()
        };
        let on = |n: NodeIx| {
            let next = continuation(g, ix, n).map(|n| &g.edges[n.ix()]);
            next.is_some_and(|n| n.lanes.iter().any(|l| l.angled()))
        };
        // From here on, meters run along the travel.
        let (start, way) = if lane.forward {
            (0.0, 1.0)
        } else {
            (len, -1.0)
        };
        let on = if lane.forward { on(e.from) } else { on(e.to) };
        let of = |u: f64| start + way * u;
        let count = (len / STEP).ceil() as usize;
        let steps: Vec<f64> = (0..=count).map(|k| (k as f64 * STEP).min(len)).collect();
        for part in steps.chunk_by(|a, b| free(of(*a)) == free(of(*b))) {
            let (from, to) = (part[0], part[part.len() - 1]);
            if !free(of(from)) {
                continue;
            }
            let lean = deep(of(f64::midpoint(from, to))) / ANGLE.tan();
            let on = on && from == 0.0;
            let lines = places(from, to, lean, on);
            for w in lines.windows(2) {
                let s = of(f64::midpoint(w[0], w[1]));
                let (open, curb) = sides(s);
                let (p, t) = at(s, curb);
                let toward = -t.perp() * (curb - open).signum();
                let facing = t * way * ANGLE.cos() + toward * ANGLE.sin();
                out.cars.push((p - facing * BACK, facing));
            }
            // The road before paints the line which both share.
            for &u in lines.iter().skip(usize::from(on)) {
                let (open, _) = at(of(u - lean), sides(of(u - lean)).0);
                let (curb, _) = at(of(u), sides(of(u)).1);
                out.lines.push([open, curb]);
            }
        }
    }
    out
}

/// Meters by which the fronts of cars reach over the curb on one side of a road,
/// 1 for the right and -1 for the left.
pub fn overhang(e: &RoadEdge, side: f32) -> f32 {
    let mut lanes = e.lanes.iter().enumerate();
    if lanes.any(|(i, l)| l.angled() && e.lane_offset(i) * side > 0.0) {
        0.9
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rtd_core::world::*;

    use super::*;

    /// A street 60 m long to the east, with stalls at the south curb.
    fn street(forward: bool) -> RoadGraph {
        let lane = |kind, width, turns| Lane {
            kind,
            forward,
            width,
            turns,
        };
        let row = [-4.0, 0.0, 4.4];
        let edge = RoadEdge {
            from: NodeIx(0),
            to: NodeIx(1),
            points: vec![[0.0; 3], [60.0, 0.0, 0.0]],
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Tertiary,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 11.0,
            lanes: vec![
                lane(LaneKind::Drive, 4.0, 0),
                lane(LaneKind::Parking, 4.4, ANGLED),
            ],
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Asphalt,
            lit: false,
            traced: Some(Arc::new(Traced {
                paint: vec![Paint::Curb, Paint::None, Paint::Curb],
                s: vec![0.0, 60.0],
                borders: [row, row].concat(),
                ..Default::default()
            })),
        };
        let node = |x| RoadNode {
            pos: [x, 0.0, 0.0],
            control: Control::None,
            junction: None,
            crosswalk: false,
            edges: vec![EdgeIx(0)],
        };
        RoadGraph {
            nodes: vec![node(0.0), node(60.0)],
            edges: vec![edge],
            ..Default::default()
        }
    }

    #[test]
    fn cars_lean_forward_with_their_noses_at_the_curb() {
        for (forward, east) in [(true, 1.0), (false, -1.0)] {
            let g = street(forward);
            let row = row(&g, EdgeIx(0), &Streets::new(&g, &Default::default()));
            assert_eq!(row.lines.len(), row.cars.len() + 1);
            assert!(row.cars.len() >= 14, "{} cars", row.cars.len());
            for (p, facing) in row.cars {
                assert!(facing.x * east > 0.5 && facing.y < -0.7);
                // The rear of a car 4.8 m long stays in the lane.
                assert!((p - facing * 2.4).y < 0.0);
            }
            for [open, curb] in row.lines {
                assert!(open.y.abs() < 0.01 && (curb.y + 4.4).abs() < 0.01);
                assert!([open, curb].iter().all(|p| (-0.01..60.01).contains(&p.x)));
            }
        }
    }
}
