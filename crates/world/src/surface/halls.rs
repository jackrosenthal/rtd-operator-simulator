//! Station halls which buses drive through under a roof.

use glam::{DVec2, Vec3};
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
    /// The outlines count meters east and north from here.
    pub origin: [f32; 2],
    /// The walls, counterclockwise.
    pub hall: Outline,
    /// Between the hall and the doors, where the lanes start to climb.
    pub mouth: Outline,
    /// Middle of the lanes through the mouth, which run east and west.
    pub through: [f64; 2],
    /// Curb of the island, counterclockwise.
    pub island: Outline,
    /// Elevations.
    pub lanes: f64,
    pub walk: f64,
}

pub const BOULDER_JUNCTION: BusLevel = BusLevel {
    origin: [-21456.2, 30237.8],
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

impl BusLevel {
    /// For `p` in the mouth, the middle of the nearer lane beside `p`.
    pub(super) fn lane(&self, p: DVec2) -> Option<DVec2> {
        let origin = DVec2::from(self.origin.map(f64::from));
        let q = p - origin;
        if q.length_squared() > 1e4 || !contains(self.mouth, q.as_vec2().to_array()) {
            return None;
        }
        let apart = |y: &f64| (y - q.y).abs();
        let nearer = |a: &f64, b: &f64| apart(a).total_cmp(&apart(b));
        let y = self.through.into_iter().min_by(nearer)?;
        Some(origin + DVec2::new(q.x, y))
    }

    /// Whether `p` lies in the hall or the mouth.
    pub(super) fn covers(&self, p: DVec2) -> bool {
        let q = p - DVec2::from(self.origin.map(f64::from));
        let q = q.as_vec2().to_array();
        contains(self.hall, q) || contains(self.mouth, q)
    }

    /// Corners of the hall and the mouth in the world.
    pub(super) fn outline(&self) -> Vec<DVec2> {
        let origin = DVec2::from(self.origin.map(f64::from));
        let corners = self.hall.iter().chain(self.mouth);
        corners
            .map(|c| origin + DVec2::from(c.map(f64::from)))
            .collect()
    }

    /// The floor at `p` within the hall.
    pub(super) fn at(&self, p: DVec2) -> Option<Hit> {
        let q = p - DVec2::from(self.origin.map(f64::from));
        if q.length_squared() > 1e4 {
            return None;
        }
        let q = q.as_vec2().to_array();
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
            .any(|g| p.distance_squared(g.hall[0]) < 2e5 && g.indoors(p))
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
