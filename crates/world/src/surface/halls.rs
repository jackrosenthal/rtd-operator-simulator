//! Station halls which buses drive through under a roof.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::garages::garages;
use rtd_core::world::Surface;

use super::{Ground, Hit, Level};

type Outline = &'static [[f32; 2]];

pub const DOWNTOWN_BOULDER: Outline = &[
    [-23633.6, 29417.9],
    [-23614.6, 29343.3],
    [-23578.7, 29352.4],
    [-23597.7, 29427.0],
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

/// Walk of Civic Center's hall on the left of the buses, from the middle of the
/// lane to the walls by Lincoln Street.  Elevations lie too far apart for the
/// step up to that street at the wall, and climb to the street within the hall.
const LINCOLN_WALK: Outline = &[
    [1154.5, -1285.1],
    [1159.3, -1280.1],
    [1172.3, -1283.0],
    [1172.3, -1334.6],
    [1149.8, -1335.1],
    [1148.5, -1326.3],
    [1150.4, -1326.0],
    [1156.3, -1323.2],
    [1161.2, -1318.6],
    [1164.4, -1312.8],
    [1165.8, -1306.5],
    [1165.4, -1300.2],
    [1163.1, -1294.9],
    [1157.3, -1287.9],
];

/// Flat floor below ground, which takes the place of the map's lanes around a
/// raised island.
pub struct BusLevel {
    /// The outlines count meters from here, along both axes.
    pub origin: [f32; 2],
    pub axes: [[f32; 2]; 2],
    /// Meters from the hall's first corner which hold the outlines.
    pub reach: f32,
    /// The walls, in order.
    pub hall: Outline,
    /// Between the hall and the doors, where the lanes start to climb.
    pub mouth: Outline,
    /// Middle of the lanes through the mouth, which run east and west.
    pub through: [f64; 2],
    /// Curb of the island, in order.
    pub island: Outline,
    /// Elevations.
    pub lanes: f64,
    pub walk: f64,
}

pub const BOULDER_JUNCTION: BusLevel = BusLevel {
    origin: [-21456.2, 30237.8],
    axes: [[1.0, 0.0], [0.0, 1.0]],
    reach: 100.0,
    hall: &[
        [0.0, -78.0],
        [54.8, -78.0],
        [54.8, -35.0],
        [53.7, -23.0],
        [53.7, 0.0],
        [21.4, 0.0],
        [0.0, -12.6],
        [0.0, -35.1],
    ],
    mouth: &[
        [-9.3, -28.5],
        [-8.4, -28.5],
        [-8.4, -30.2],
        [0.0, -35.1],
        [0.0, -12.6],
        [-7.7, -17.1],
        [-9.3, -17.1],
    ],
    through: [-19.3, -25.8],
    island: &[
        [16.1, -11.5],
        [13.7, -13.4],
        [12.0, -16.3],
        [9.5, -36.4],
        [9.5, -38.4],
        [11.1, -42.2],
        [11.6, -44.6],
        [11.6, -61.0],
        [11.8, -64.3],
        [12.8, -67.2],
        [14.7, -68.7],
        [17.1, -69.0],
        [38.7, -67.2],
        [41.6, -65.8],
        [43.3, -63.4],
        [44.7, -59.5],
        [46.8, -42.2],
        [46.6, -40.5],
        [44.5, -36.0],
        [44.1, -31.2],
        [42.8, -16.7],
        [41.6, -13.4],
        [39.2, -11.2],
        [37.0, -10.5],
        [20.0, -10.5],
    ],
    lanes: 1601.2,
    walk: 1601.35,
};

/// The bus concourse below 17th Street, toward the river and northeast, from
/// RTD's floor plan; see `docs/research/union-station.md`.  The hall opens at its
/// northeast corners to the ramps.
pub const UNION_STATION: BusLevel = BusLevel {
    origin: [0.0, 0.0],
    axes: [[-0.70509, 0.70911], [0.70911, 0.70509]],
    reach: 305.0,
    hall: &[
        [73.0, 7.8],
        [371.1, 7.8],
        [371.1, 42.5],
        [362.1, 52.3],
        [73.0, 52.3],
    ],
    mouth: &[],
    through: [0.0, 0.0],
    island: &[
        [83.9, 28.63],
        [84.0, 33.28],
        [84.3, 34.78],
        [84.9, 36.20],
        [85.9, 37.64],
        [87.6, 38.98],
        [89.2, 39.70],
        [90.6, 39.89],
        [96.4, 40.00],
        [108.8, 39.94],
        [110.7, 39.62],
        [113.7, 38.44],
        [115.4, 37.93],
        [117.1, 37.71],
        [119.3, 37.93],
        [130.8, 39.71],
        [133.8, 39.69],
        [135.8, 39.35],
        [139.5, 37.94],
        [140.7, 37.66],
        [141.5, 37.62],
        [143.9, 37.86],
        [155.2, 39.64],
        [156.9, 39.63],
        [158.2, 39.48],
        [163.1, 37.79],
        [165.1, 37.59],
        [178.1, 39.53],
        [180.6, 39.57],
        [181.6, 39.47],
        [182.8, 39.13],
        [186.7, 37.66],
        [188.4, 37.49],
        [200.7, 39.46],
        [202.1, 39.62],
        [204.9, 39.68],
        [206.9, 39.51],
        [208.1, 39.15],
        [211.0, 37.88],
        [213.2, 37.60],
        [225.6, 39.16],
        [232.0, 39.74],
        [234.5, 39.48],
        [237.9, 38.04],
        [239.1, 37.74],
        [240.4, 37.62],
        [258.4, 39.71],
        [260.3, 39.46],
        [261.5, 39.06],
        [263.5, 38.11],
        [265.5, 37.70],
        [267.5, 37.74],
        [284.0, 39.70],
        [286.0, 39.49],
        [289.7, 38.02],
        [290.9, 37.73],
        [292.1, 37.65],
        [310.1, 39.78],
        [313.0, 39.91],
        [314.8, 39.61],
        [316.4, 39.00],
        [318.8, 38.65],
        [351.9, 38.72],
        [354.3, 38.54],
        [355.4, 38.22],
        [356.6, 37.68],
        [358.3, 36.31],
        [359.4, 34.73],
        [359.9, 33.38],
        [360.2, 31.67],
        [360.2, 24.54],
        [360.2, 23.55],
        [359.9, 22.09],
        [359.4, 20.95],
        [358.4, 19.53],
        [357.1, 18.38],
        [356.5, 17.98],
        [355.8, 17.65],
        [354.4, 17.31],
        [352.9, 17.48],
        [349.3, 19.02],
        [347.2, 19.33],
        [329.2, 17.24],
        [327.2, 17.50],
        [324.5, 18.69],
        [323.1, 19.14],
        [321.4, 19.32],
        [303.4, 17.25],
        [301.4, 17.54],
        [297.9, 18.94],
        [296.7, 19.21],
        [295.2, 19.30],
        [277.5, 17.22],
        [276.5, 17.27],
        [275.0, 17.60],
        [271.3, 18.96],
        [269.4, 19.28],
        [267.9, 19.18],
        [256.6, 17.42],
        [254.6, 17.27],
        [252.6, 17.51],
        [248.4, 19.01],
        [246.7, 19.28],
        [245.5, 19.22],
        [233.2, 17.30],
        [230.7, 17.22],
        [228.8, 17.47],
        [224.3, 19.10],
        [222.3, 19.31],
        [220.4, 19.08],
        [209.8, 17.30],
        [208.6, 17.20],
        [207.1, 17.17],
        [205.3, 17.34],
        [200.4, 18.98],
        [198.4, 19.17],
        [185.7, 17.17],
        [184.4, 17.11],
        [182.8, 17.38],
        [178.5, 18.90],
        [176.6, 19.16],
        [163.8, 17.24],
        [159.8, 17.12],
        [157.4, 17.47],
        [154.4, 18.61],
        [152.7, 19.09],
        [151.5, 19.21],
        [150.5, 19.16],
        [137.1, 17.10],
        [135.3, 16.98],
        [131.2, 17.12],
        [127.8, 18.14],
        [126.1, 18.29],
        [90.5, 18.41],
        [88.8, 18.84],
        [87.5, 19.42],
        [86.2, 20.47],
        [85.0, 21.98],
        [84.5, 22.85],
        [84.2, 23.97],
    ],
    lanes: 1575.15,
    walk: 1575.3,
};

pub(super) const BUS_LEVELS: [BusLevel; 2] = [BOULDER_JUNCTION, UNION_STATION];

impl BusLevel {
    /// Where `p` lies in the outlines, or `None` far away.
    fn local(&self, p: DVec2) -> Option<[f32; 2]> {
        let q = p - DVec2::from(self.origin.map(f64::from));
        let q = self
            .axes
            .map(|a| q.dot(DVec2::from(a.map(f64::from))) as f32);
        let away = Vec2::from(q).distance(Vec2::from(self.hall[0]));
        (away < self.reach).then_some(q)
    }

    fn world(&self, q: [f64; 2]) -> DVec2 {
        let [a, b] = self.axes.map(|a| DVec2::from(a.map(f64::from)));
        DVec2::from(self.origin.map(f64::from)) + a * q[0] + b * q[1]
    }

    /// For `p` in the mouth, the middle of the nearer lane beside `p`.
    pub(super) fn lane(&self, p: DVec2) -> Option<DVec2> {
        let q = self.local(p).filter(|q| contains(self.mouth, *q))?;
        let [x, y] = q.map(f64::from);
        let apart = |a: &f64| (a - y).abs();
        let nearer = |a: &f64, b: &f64| apart(a).total_cmp(&apart(b));
        let y = self.through.into_iter().min_by(nearer)?;
        Some(self.world([x, y]))
    }

    /// Whether `p` lies in the hall or the mouth.
    pub fn covers(&self, p: DVec2) -> bool {
        self.local(p)
            .is_some_and(|q| contains(self.hall, q) || contains(self.mouth, q))
    }

    /// Corners of the hall and the mouth in the world.
    pub(super) fn outline(&self) -> Vec<DVec2> {
        let corners = self.hall.iter().chain(self.mouth);
        corners.map(|c| self.world(c.map(f64::from))).collect()
    }

    /// The floor at `p` within the hall.
    pub(super) fn at(&self, p: DVec2) -> Option<Hit> {
        let q = self.local(p)?;
        let (z, ground) = if contains(self.island, q) {
            (self.walk, Ground::Sidewalk)
        } else if contains(self.hall, q) {
            (self.lanes, Ground::Road(Surface::Concrete))
        } else {
            return None;
        };
        Some(Hit {
            z,
            normal: Vec3::Z,
            ground,
            level: Level::Tunnel,
            edge: None,
        })
    }
}

/// Height of Civic Center's walk by Lincoln Street, which falls with the lane.
pub fn lincoln_height(p: DVec2) -> f64 {
    1596.19 + 0.0044 * (p.y + 1294.5)
}

/// The same within the walk, where the map's ground is wrong.
pub fn lincoln_walk(p: DVec2) -> Option<f64> {
    let near = p.distance_squared(DVec2::new(1160.0, -1308.0)) < 1e3;
    (near && contains(LINCOLN_WALK, p.as_vec2().to_array())).then(|| lincoln_height(p))
}

/// Whether a hall's roof keeps snow and rain off the ground at `p`.
pub fn indoors(p: DVec2) -> bool {
    [DOWNTOWN_BOULDER, CIVIC_CENTER, AIRPORT]
        .into_iter()
        .any(|h| {
            // Corners lie within 200 m of each other.
            let first = DVec2::new(f64::from(h[0][0]), f64::from(h[0][1]));
            p.distance_squared(first) < 4e4 && contains(h, p.as_vec2().to_array())
        })
        || garages()
            .iter()
            .filter_map(|g| Some((g, g.hall.first()?)))
            .any(|(g, corner)| p.distance_squared(*corner) < 2e5 && g.indoors(p))
}

fn contains(ring: Outline, [x, y]: [f32; 2]) -> bool {
    let mut inside = false;
    let Some(&(mut b)) = ring.last() else {
        return false;
    };
    for &a in ring {
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        b = a;
    }
    inside
}

#[cfg(test)]
mod tests {
    use rtd_core::geo::TileId;

    use super::*;
    use crate::surface::{Sheet, TileSurface, Triangle};

    #[test]
    fn bus_level_replaces_the_mapped_lanes_below_the_plaza() {
        let level = BOULDER_JUNCTION;
        let origin = DVec2::from(level.origin.map(f64::from));
        let id = TileId::containing(origin + DVec2::new(0.0, -50.0));
        let sheet = |z: f32, level, ground| {
            let o = (origin - id.origin()).as_vec2();
            let corner = |x: f32, y: f32| (o + glam::vec2(x, y)).extend(z);
            Sheet {
                positions: vec![
                    corner(-20.0, -90.0),
                    corner(180.0, -90.0),
                    corner(-20.0, 110.0),
                ],
                triangles: vec![Triangle {
                    v: [0, 1, 2],
                    ground,
                    edge: None,
                }],
                level,
                ..Sheet::default()
            }
        };
        let sheets = vec![
            sheet(1606.0, Level::Base, Ground::Paving),
            sheet(1601.4, Level::Tunnel, Ground::CurbTop),
        ];
        let surface = TileSurface::new(id, sheets, vec![]);
        let z = |x: f64, y: f64, near: f64| {
            let hit = surface.at(origin + DVec2::new(x, y), near, 1.2).unwrap();
            (hit.z * 100.0).round() / 100.0
        };
        assert_eq!(z(9.2, -50.0, 1601.4), 1601.2);
        assert_eq!(z(15.0, -50.0, 1601.4), 1601.35);
        assert_eq!(z(15.0, -50.0, 1606.0), 1606.0);
        assert_eq!(z(-5.0, -35.0, 1601.4), 1601.4);
    }
}
