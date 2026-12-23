//! World coordinates: meters east (x), north (y), and up (z, NAVD88) on a
//! transverse Mercator plane centered on Denver Union Station.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

pub type WorldPos = DVec3;

pub const ORIGIN_LAT: f64 = 39.7527;
pub const ORIGIN_LON: f64 = -105.0;

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);
const EP2: f64 = E2 / (1.0 - E2);

fn meridian_arc(phi: f64) -> f64 {
    let (e4, e6) = (E2 * E2, E2 * E2 * E2);
    A * ((1.0 - E2 / 4.0 - 3.0 * e4 / 64.0 - 5.0 * e6 / 256.0) * phi
        - (3.0 * E2 / 8.0 + 3.0 * e4 / 32.0 + 45.0 * e6 / 1024.0) * (2.0 * phi).sin()
        + (15.0 * e4 / 256.0 + 45.0 * e6 / 1024.0) * (4.0 * phi).sin()
        - (35.0 * e6 / 3072.0) * (6.0 * phi).sin())
}

/// WGS84 degrees to world meters.
pub fn project(lat: f64, lon: f64) -> DVec2 {
    let phi = lat.to_radians();
    let (sin, cos) = phi.sin_cos();
    let n = A / (1.0 - E2 * sin * sin).sqrt();
    let t = (sin / cos).powi(2);
    let c = EP2 * cos * cos;
    let a = (lon - ORIGIN_LON).to_radians() * cos;
    let x = n
        * (a + (1.0 - t + c) * a.powi(3) / 6.0
            + (5.0 - 18.0 * t + t * t + 72.0 * c - 58.0 * EP2) * a.powi(5) / 120.0);
    let y = meridian_arc(phi) - meridian_arc(ORIGIN_LAT.to_radians())
        + n * (sin / cos)
            * (a * a / 2.0
                + (5.0 - t + 9.0 * c + 4.0 * c * c) * a.powi(4) / 24.0
                + (61.0 - 58.0 * t + t * t + 600.0 * c - 330.0 * EP2) * a.powi(6) / 720.0);
    DVec2::new(x, y)
}

/// World meters to WGS84 `(lat, lon)` degrees.
pub fn unproject(p: DVec2) -> (f64, f64) {
    let mut lat = ORIGIN_LAT + p.y / 111_000.0;
    let mut lon = ORIGIN_LON + p.x / (111_000.0 * lat.to_radians().cos());
    for _ in 0..8 {
        let err = p - project(lat, lon);
        lat += err.y / 111_000.0;
        lon += err.x / (111_000.0 * lat.to_radians().cos());
    }
    (lat, lon)
}

pub const TILE_SIZE: f64 = 512.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TileId {
    pub x: i32,
    pub y: i32,
}

impl TileId {
    pub fn containing(p: DVec2) -> Self {
        let t = (p / TILE_SIZE).floor();
        Self {
            x: t.x as i32,
            y: t.y as i32,
        }
    }

    /// Southwest corner.
    pub fn origin(self) -> DVec2 {
        DVec2::new(self.x as f64, self.y as f64) * TILE_SIZE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_round_trips_across_the_district() {
        for (lat, lon) in [(39.8561, -104.6737), (40.1672, -105.1019), (39.4, -105.5)] {
            let (la, lo) = unproject(project(lat, lon));
            assert!((la - lat).abs() < 1e-9 && (lo - lon).abs() < 1e-9);
        }
    }

    #[test]
    fn projection_matches_utm_13n() {
        // UTM 13N shares the -105 meridian; easting = 500000 + 0.9996 * x.
        let p = project(39.8561, -104.6737);
        assert!((500_000.0 + 0.9996 * p.x - 527_910.0).abs() < 30.0);
    }
}
