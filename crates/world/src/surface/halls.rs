//! Station halls which buses drive through at street level, under a roof.

use glam::DVec2;

type Outline = &'static [[f32; 2]];

pub const DOWNTOWN_BOULDER: Outline = &[
    [-23631.0, 29401.0],
    [-23616.0, 29345.1],
    [-23580.3, 29354.6],
    [-23599.0, 29428.1],
    [-23635.4, 29417.9],
];
pub const AIRPORT: Outline = &[
    [27846.0, 10610.0],
    [27991.0, 10610.0],
    [27991.0, 10633.6],
    [27846.0, 10633.6],
];
/// Station below the deck, counterclockwise from the end of the front by
/// Cheyenne Place.
pub const CIVIC_CENTER: Outline = &[
    [1149.8, -1335.2],
    [1175.6, -1335.9],
    [1176.0, -1324.2],
    [1176.2, -1300.2],
    [1171.4, -1305.8],
    [1164.4, -1305.7],
    [1147.1, -1288.9],
    [1147.1, -1284.7],
    [1142.9, -1284.8],
    [1135.9, -1277.9],
    [1131.4, -1282.4],
    [1130.7, -1285.1],
    [1129.3, -1291.0],
    [1127.9, -1297.0],
    [1127.3, -1303.3],
    [1127.8, -1309.6],
    [1129.0, -1313.8],
    [1129.5, -1315.7],
    [1130.9, -1318.5],
    [1132.3, -1321.4],
    [1134.2, -1323.9],
    [1136.2, -1326.4],
    [1139.3, -1329.2],
    [1140.9, -1330.7],
    [1143.6, -1332.3],
    [1146.3, -1333.9],
    [1148.0, -1334.6],
];
/// Whether a hall's roof keeps snow and rain off the ground at `p`.
pub fn indoors(p: DVec2) -> bool {
    [DOWNTOWN_BOULDER, CIVIC_CENTER, AIRPORT]
        .into_iter()
        .any(|h| {
            // Corners lie within 200 m of each other.
            let first = DVec2::new(f64::from(h[0][0]), f64::from(h[0][1]));
            p.distance_squared(first) < 4e4 && contains(h, p.as_vec2().to_array())
        })
}

fn contains(ring: Outline, [x, y]: [f32; 2]) -> bool {
    let mut inside = false;
    let mut b = ring[ring.len() - 1];
    for &a in ring {
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        b = a;
    }
    inside
}
