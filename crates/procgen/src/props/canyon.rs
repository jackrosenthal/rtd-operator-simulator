//! What stands beside CO 119 in Boulder Canyon.

use std::sync::LazyLock;

use glam::{DVec2, Vec2};
use rtd_core::geo::project;

use super::mountain::Guard::{self, Open, Rail, Wall};

/// Latitude, longitude, and bearing of a driver who heads west, and what
/// stands to the left and to the right from there on.  Read from street photos
/// of October 2025.
const SEEN: &[(f64, f64, u16, Guard, Guard)] = &[
    (40.01380, -105.29350, 250, Open, Open),
    (40.01357, -105.29639, 253, Open, Rail),
    (40.01363, -105.29881, 291, Open, Open),
    (40.01417, -105.30099, 253, Open, Open),
    (40.01246, -105.30217, 211, Wall, Open),
    (40.01212, -105.30466, 278, Wall, Rail),
    (40.01183, -105.30707, 239, Wall, Rail),
    (40.01228, -105.30934, 342, Rail, Rail),
    (40.01345, -105.31032, 320, Open, Open),
    (40.01382, -105.31078, 313, Open, Rail),
    (40.01504, -105.31266, 291, Open, Open),
    (40.01364, -105.31456, 210, Open, Rail),
    (40.01484, -105.32044, 275, Open, Rail),
    (40.01491, -105.32298, 302, Open, Open),
    (40.01535, -105.32534, 260, Wall, Open),
    (40.01404, -105.32689, 158, Rail, Wall),
    (40.01273, -105.32477, 170, Rail, Open),
    (40.01114, -105.32630, 215, Open, Open),
    (40.00925, -105.32606, 175, Open, Rail),
    (40.00862, -105.32858, 273, Open, Open),
    (40.00724, -105.33288, 248, Open, Open),
    (40.00684, -105.33354, 222, Open, Rail),
    (40.00535, -105.33530, 236, Rail, Open),
    (40.00540, -105.33670, 280, Open, Open),
    (40.00621, -105.34185, 250, Open, Open),
    (40.00589, -105.34636, 266, Open, Open),
    (40.00559, -105.34893, 265, Rail, Open),
    (40.00554, -105.35131, 236, Open, Open),
    (40.00432, -105.35342, 247, Wall, Open),
    (40.00403, -105.35577, 262, Open, Open),
    (40.00379, -105.36186, 260, Open, Open),
    (40.00249, -105.36888, 215, Open, Open),
    (40.00080, -105.37029, 254, Rail, Open),
    (40.00121, -105.37264, 286, Open, Open),
    (40.00439, -105.37787, 284, Open, Open),
    (40.00324, -105.38230, 196, Open, Open),
    (40.00143, -105.38291, 200, Rail, Open),
    (39.99973, -105.38405, 235, Wall, Open),
    (39.99958, -105.38641, 282, Wall, Open),
    (40.00101, -105.38826, 305, Open, Open),
    (40.00149, -105.39077, 289, Rail, Open),
    (40.00236, -105.39285, 298, Open, Open),
    (40.00274, -105.39534, 272, Rail, Open),
    (40.00311, -105.39780, 297, Open, Open),
    (40.00374, -105.40268, 288, Open, Open),
    (40.00440, -105.40440, 288, Wall, Open),
    (40.00459, -105.40560, 275, Open, Open),
    (40.00430, -105.40721, 239, Wall, Open),
    (40.00312, -105.40920, 241, Open, Open),
    (40.00231, -105.41130, 248, Rail, Open),
    (40.00150, -105.41331, 208, Rail, Open),
    (39.99959, -105.41301, 176, Wall, Open),
    (39.99713, -105.41612, 301, Wall, Open),
    (39.99764, -105.41842, 243, Open, Open),
    (39.99434, -105.41814, 131, Open, Open),
    (39.99278, -105.41697, 193, Rail, Open),
    (39.99166, -105.41906, 244, Open, Open),
    (39.99067, -105.42603, 261, Open, Open),
    (39.98958, -105.42793, 207, Open, Open),
    (39.98809, -105.42918, 238, Rail, Open),
    (39.98799, -105.43171, 283, Open, Open),
    (39.98711, -105.43851, 303, Open, Rail),
    (39.98384, -105.44433, 229, Open, Open),
    (39.98282, -105.45108, 251, Open, Open),
    (39.98210, -105.45346, 246, Open, Open),
    (39.98067, -105.45512, 199, Rail, Open),
    (39.97914, -105.45626, 245, Open, Open),
    (39.97796, -105.45811, 213, Open, Open),
    (39.97172, -105.47338, 243, Open, Open),
    (39.97203, -105.47881, 256, Open, Open),
    (39.97078, -105.48054, 195, Rail, Open),
    (39.96887, -105.48117, 194, Rail, Open),
    (39.96749, -105.48261, 277, Rail, Open),
    (39.96841, -105.48477, 282, Rail, Open),
    (39.96864, -105.48731, 277, Open, Open),
    (39.96718, -105.49406, 267, Open, Open),
    (39.96584, -105.50122, 256, Open, Open),
    (39.96437, -105.50580, 245, Open, Open),
];

/// Feet of blasted walls, from east to west, which stand on the right: latitude,
/// longitude, and height in meters.  Land has one height every 8 m, which turns
/// these walls into slopes.  Read from the survey of 2020 with one height per
/// meter.
pub(crate) const WALLS: &[&[(f64, f64, f32)]] = &[
    // West of Barker Dam.
    &[
        (39.967628, -105.481982, 0.4),
        (39.967591, -105.482051, 2.4),
        (39.967563, -105.482126, 4.0),
        (39.967539, -105.482205, 5.2),
        (39.967528, -105.482292, 6.0),
        (39.967515, -105.482373, 6.2),
        (39.967507, -105.482461, 5.7),
        (39.967509, -105.482545, 5.4),
        (39.967518, -105.482633, 5.8),
        (39.967534, -105.482717, 5.9),
        (39.967559, -105.482800, 5.2),
        (39.967587, -105.482881, 3.3),
        (39.967623, -105.482954, 1.0),
    ],
];

/// Places on the highway through the canyon within `reach` meters of `p`.
pub(crate) fn places(p: DVec2, reach: f64) -> impl Iterator<Item = DVec2> {
    SEEN.iter()
        .map(|&(lat, lon, ..)| project(lat, lon))
        .filter(move |at| at.distance(p) < reach)
}

/// Whether the highway at `p` runs through the canyon, whose mouth reaches into
/// Boulder.
pub(crate) fn runs_through(p: DVec2) -> bool {
    places(p, 350.0).next().is_some()
}

/// What stands at the edge of the highway at `p`, where `out` points away from
/// the road.
pub(super) fn guard(p: Vec2, out: Vec2) -> Option<Guard> {
    /// From a place to the nearest photo.
    const REACH: f32 = 700.0;
    static PLACES: LazyLock<Vec<(Vec2, Vec2, [Guard; 2])>> = LazyLock::new(|| {
        SEEN.iter()
            .map(|&(lat, lon, bearing, left, right)| {
                let (sin, cos) = f32::from(bearing).to_radians().sin_cos();
                let ahead = Vec2::new(sin, cos);
                (project(lat, lon).as_vec2(), ahead.perp(), [left, right])
            })
            .collect()
    });
    let (at, left, [l, r]) = PLACES
        .iter()
        .min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p)))?;
    (at.distance(p) < REACH).then_some(if left.dot(out) > 0.0 { *l } else { *r })
}
