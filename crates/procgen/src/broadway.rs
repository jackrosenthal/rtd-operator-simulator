//! Paint on Broadway in Boulder at Regent Drive and at Table Mesa Drive which
//! no rule places, from the city's drawings of 2026.

use glam::{DVec2, Vec2, dvec2};
use rtd_core::world::{TURN_LEFT, TURN_THROUGH};

use crate::glyphs;

/// Travel in the bus lanes: at Regent Drive, past the signal there, and at Table
/// Mesa Drive.
const REGENT: DVec2 = dvec2(-0.9005, 0.4348);
const PAST: DVec2 = dvec2(-0.8222, 0.5693);
const MESA: DVec2 = dvec2(0.5642, -0.8256);

/// Middles of "BUS" and "ONLY", and the width of the red panels below, or 0.
const WORDS: [([DVec2; 2], DVec2, f64); 4] = [
    (
        [dvec2(-22824.66, 27869.32), dvec2(-22829.79, 27871.81)],
        REGENT,
        3.2,
    ),
    (
        [dvec2(-22892.20, 27907.46), dvec2(-22896.88, 27910.71)],
        PAST,
        3.0,
    ),
    // This lane is red from end to end.
    (
        [dvec2(-21362.74, 25910.50), dvec2(-21361.11, 25908.10)],
        MESA,
        0.0,
    ),
    (
        [dvec2(-21370.64, 25904.47), dvec2(-21368.98, 25902.09)],
        MESA,
        0.0,
    ),
];

/// Green bars where bicycles cross: middles of the first and the last bar, how
/// many, the way along a bar, and the length of one.
const BARS: [(DVec2, DVec2, usize, DVec2, f64); 3] = [
    (
        dvec2(-21342.83, 25903.48),
        dvec2(-21361.58, 25887.73),
        11,
        MESA,
        1.7,
    ),
    (
        dvec2(-21336.98, 25917.23),
        dvec2(-21336.88, 25913.33),
        3,
        dvec2(0.9998, -0.0200),
        1.3,
    ),
    (
        dvec2(-21378.06, 25876.92),
        dvec2(-21389.81, 25868.52),
        8,
        dvec2(0.5550, -0.8319),
        2.0,
    ),
];

/// Where bicycles wait ahead of the cars on Table Mesa Drive.
const BOX: [DVec2; 4] = [
    dvec2(-21360.46, 25865.37),
    dvec2(-21357.46, 25867.72),
    dvec2(-21354.61, 25863.77),
    dvec2(-21358.81, 25862.22),
];

const REACH: f64 = 150.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Paint {
    Red,
    Green,
    /// Below the green.
    White,
}

fn bar(p: DVec2, way: DVec2, long: f64, wide: f64) -> [DVec2; 4] {
    let (a, b) = (way * long / 2.0, way.perp() * wide / 2.0);
    [p - a - b, p + a - b, p + a + b, p - a + b]
}

pub fn paint() -> Vec<(Paint, [DVec2; 4])> {
    let mut out = vec![(Paint::Green, BOX)];
    for (places, way, panel) in WORDS.into_iter().filter(|w| w.2 > 0.0) {
        out.extend(places.map(|p| (Paint::Red, bar(p, way, 3.0, panel))));
    }
    for (first, last, count, way, long) in BARS {
        for k in 0..count {
            let p = first.lerp(last, k as f64 / (count - 1) as f64);
            out.push((Paint::White, bar(p, way, long, 0.7)));
            out.push((Paint::Green, bar(p, way, long - 0.3, 0.7)));
        }
    }
    out
}

/// Words and arrows in the bus lanes: shapes, place, and way of travel.
pub fn stamps() -> Vec<(Vec<Vec<Vec2>>, DVec2, DVec2)> {
    let mut out = vec![
        (
            glyphs::arrow(TURN_THROUGH),
            dvec2(-22835.26, 27874.35),
            REGENT,
        ),
        (glyphs::arrow(TURN_LEFT), dvec2(-21359.58, 25904.88), MESA),
        (
            glyphs::arrow(TURN_THROUGH),
            dvec2(-21367.43, 25899.98),
            MESA,
        ),
    ];
    for (places, way, _) in WORDS {
        for (text, p) in ["BUS", "ONLY"].into_iter().zip(places) {
            out.push((glyphs::word(text, 2.2, 2.5), p - way * 1.25, way));
        }
    }
    out
}

/// Whether a place belongs to the two intersections, where the marks here
/// replace a bus lane's usual ones.
pub fn covers(p: DVec2) -> bool {
    WORDS.iter().any(|w| w.0[0].distance(p) < REACH)
}

/// Whether the bus lane and the lane for right turns are concrete here: ahead of
/// the signal at Regent Drive.
pub fn concrete(p: DVec2) -> bool {
    WORDS[0].0[0].distance(p) < 40.0
}
