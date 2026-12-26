//! Leads published shapes of buses to stops, where they begin, end, or run
//! elsewhere.

use glam::DVec2;
use rtd_core::curbs::Bay;
use rtd_core::geo;

use crate::geom;
use crate::matching::Matcher;

/// A stop of a shape.
pub struct End<'a> {
    pub shape: &'a str,
    pub id: &'a str,
    pub at: DVec2,
    /// Meters along the shape, and how far off that may be.
    pub traveled: (f64, f64),
}

/// Where a shape passes a place, given about how far along, and how far off that
/// may be: the distance to the shape, and the meters along.
fn passes(shape: &[DVec2], p: DVec2, (about, off): (f64, f64)) -> Option<(f64, f64)> {
    let cum = geom::cumulative(shape);
    let near = shape.windows(2).zip(&cum).filter_map(|(w, s)| {
        let (d, t) = geom::seg_dist(p, w[0], w[1]);
        let s = s + w[0].distance(w[1]) * t;
        ((s - about).abs() < off).then_some((d, s))
    });
    near.min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Moves the straight run of a shape past a bay onto the bay's lane.
pub fn slide(shape: &mut [DVec2], bay: &Bay) {
    /// Meters a shape may miss the lane, and may begin after or end before the
    /// point on the lane.
    const BESIDE: f64 = 20.0;
    const SHORT: f64 = 60.0;
    let Some(lane) = bay.lane else { return };
    let run = |w: &[DVec2]| (w[1] - w[0]).normalize_or_zero();
    let near = (0..shape.len() - 1)
        .filter(|&i| run(&shape[i..]).dot(bay.along) > 0.8)
        .filter(|&i| geom::seg_dist(lane, shape[i], shape[i + 1]).0 < SHORT)
        .map(|i| (run(&shape[i..]).perp_dot(lane - shape[i]).abs(), i))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, i)) = near.filter(|n| n.0 < BESIDE) else {
        return;
    };
    let (from, across) = (shape[i], run(&shape[i..]).perp());
    let straight = |p: &DVec2| (*p - from).dot(across).abs() < 1.5;
    let first = i - shape[..i].iter().rev().take_while(|p| straight(p)).count();
    let last = i + shape[i..].iter().take_while(|p| straight(p)).count();
    let by = across * (lane - from).dot(across);
    shape[first..last].iter_mut().for_each(|p| *p += by);
}

/// Puts a way in place of the part of a shape before or after `s`.
fn splice(shape: &[DVec2], s: f64, way: Vec<DVec2>, last: bool) -> Vec<DVec2> {
    let cum = geom::cumulative(shape);
    let rest = shape.iter().zip(&cum);
    let mut out: Vec<DVec2> = if last {
        let rest = rest.filter(|(_, c)| **c < s - 1.0).map(|(p, _)| *p);
        rest.chain(way).collect()
    } else {
        let rest = rest.filter(|(_, c)| **c > s + 1.0).map(|(p, _)| *p);
        way.into_iter().chain(rest).collect()
    };
    out.dedup();
    out
}

/// Leads a shape to a stop over the streets, where the shape begins after the
/// first stop, ends before the last one, or misses the stop.
pub fn lead(m: &Matcher, shape: &[DVec2], end: &End, last: bool) -> Option<Vec<DVec2>> {
    /// Meters a shape may lack at an end, and may run beside a stop.
    const SHORT: f64 = 10.0;
    const BESIDE: f64 = 30.0;
    /// Farther away, the shape is wrong for more than the stop.
    const MOST: f64 = 400.0;
    /// Meters which a join farther along has to save.
    const LOOP: f64 = 30.0;
    let cum = geom::cumulative(shape);
    let total = cum[cum.len() - 1];
    let (d, s) = passes(shape, end.at, end.traveled)?;
    let (p, dir) = geom::point_at(shape, &cum, s);
    let beyond = if last { end.at - p } else { p - end.at }.dot(dir);
    if beyond < SHORT && d < BESIDE {
        return None;
    }
    let (lat, lon) = geo::unproject(end.at);
    let (stop, line) = (end.id, end.shape);
    if d > MOST {
        tracing::warn!(stop, line, lat, lon, d, "a shape misses the end by far");
        return None;
    }
    let join = |near: f64| {
        let mut best: Option<(f64, f64, Vec<DVec2>)> = None;
        // Joining the shape farther away may save a loop.
        for reach in [0.0, 40.0, 80.0, 160.0, 320.0] {
            let reach = reach + (1.5 * d).max(40.0);
            let to = if last { s - reach } else { s + reach };
            if !(0.0..=total).contains(&to) {
                break;
            }
            let (p, dir) = geom::point_at(shape, &cum, to);
            let longest = 3.0 * d + 1.5 * reach + 60.0;
            let way = if last {
                m.between((p, Some(dir)), (end.at, None), near, longest)
            } else {
                m.between((end.at, None), (p, Some(dir)), near, longest)
            };
            let Some(way) = way else { continue };
            let more = geom::length(&way) - reach;
            if best.as_ref().is_none_or(|b| more < b.0 - LOOP) {
                best = Some((more, to, way));
            }
        }
        best
    };
    // The nearest road may be on another level.
    if let Some((more, to, way)) = join(1.0).or_else(|| join(f64::INFINITY)) {
        let reach = (to - s).abs();
        tracing::info!(stop, line, lat, lon, d, reach, more, last, "led to a stop");
        return Some(splice(shape, to, way, last));
    }
    tracing::warn!(stop, line, lat, lon, d, last, "no way to a stop");
    None
}

/// Leads a shape to a stop in the middle, and back.
pub fn call(m: &Matcher, shape: &[DVec2], stop: &End) -> Option<Vec<DVec2>> {
    /// Meters more by which the place along the shape may be off, since the shape
    /// passes such a stop only once.
    const OFF: f64 = 1500.0;
    let cum = geom::cumulative(shape);
    let (about, off) = stop.traveled;
    let (_, s) = passes(shape, stop.at, (about, off + OFF))?;
    let (p, _) = geom::point_at(shape, &cum, s);
    let next = cum.partition_point(|c| *c <= s);
    let to: Vec<DVec2> = shape[..next].iter().copied().chain([p]).collect();
    let from: Vec<DVec2> = [p]
        .into_iter()
        .chain(shape[next..].iter().copied())
        .collect();
    let part = |about| End {
        traveled: (about, 1.0),
        ..*stop
    };
    let mut out = lead(m, &to, &part(s), true)?;
    out.extend(lead(m, &from, &part(0.0), false)?);
    out.dedup();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_moves_onto_the_lane_of_a_bay() {
        let p = DVec2::new;
        let bay = Bay {
            stop_id: String::new(),
            front: p(5.0, 60.0),
            along: DVec2::Y,
            sign: DVec2::ZERO,
            lane: Some(DVec2::ZERO),
        };
        // North past the bay, one lane too far east, and then west.
        let mut shape = [p(10.0, 25.0), p(10.0, 80.0), p(-90.0, 80.0)];
        slide(&mut shape, &bay);
        assert_eq!(shape, [p(0.0, 25.0), p(0.0, 80.0), p(-90.0, 80.0)]);
    }
}
