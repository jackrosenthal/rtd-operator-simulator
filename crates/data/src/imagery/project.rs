//! Map projections of the imagery, as `(east, north)` in the source's units.

use glam::DVec2;
use rtd_core::geo;

const A: f64 = 6_378_137.0;
const E2: f64 = 0.006_694_380_022_9;
/// Meters.
pub const US_FOOT: f64 = 1200.0 / 3937.0;

/// NAD83 State Plane, Colorado Central, in US survey feet (EPSG 6428).
pub fn state_plane(lat: f64, lon: f64) -> DVec2 {
    let e = E2.sqrt();
    let m = |p: f64| p.cos() / (1.0 - E2 * p.sin().powi(2)).sqrt();
    let t = |p: f64| {
        let s = e * p.sin();
        (std::f64::consts::FRAC_PI_4 - p / 2.0).tan() / ((1.0 - s) / (1.0 + s)).powf(e / 2.0)
    };
    let (p1, p2) = (39.75f64.to_radians(), 38.45f64.to_radians());
    let (origin, meridian) = ((37.0 + 50.0 / 60.0f64).to_radians(), -105.5);
    let n = (m(p1) / m(p2)).ln() / (t(p1) / t(p2)).ln();
    let f = m(p1) / (n * t(p1).powf(n));
    let rho = |p: f64| A * f * t(p).powf(n);
    let theta = n * (lon - meridian).to_radians();
    let r = rho(lat.to_radians());
    DVec2::new(
        914_401.828_9 + r * theta.sin(),
        304_800.609_6 + rho(origin) - r * theta.cos(),
    ) / US_FOOT
}

/// World position of a point in Colorado Central State Plane feet.
pub fn from_state_plane(p: DVec2) -> DVec2 {
    let (mut lat, mut lon) = (geo::ORIGIN_LAT, geo::ORIGIN_LON);
    for _ in 0..8 {
        let err = (p - state_plane(lat, lon)) * US_FOOT;
        lat += err.y / 111_000.0;
        lon += err.x / (111_000.0 * lat.to_radians().cos());
    }
    geo::project(lat, lon)
}

/// UTM zone 13N in meters, which shares the world's central meridian.
pub fn utm(lat: f64, lon: f64) -> DVec2 {
    let equator = geo::project(0.0, geo::ORIGIN_LON).y;
    let p = geo::project(lat, lon);
    DVec2::new(500_000.0 + 0.9996 * p.x, 0.9996 * (p.y - equator))
}

/// Web Mercator, as a fraction of the world's width from the northwest corner.
pub fn mercator(lat: f64, lon: f64) -> DVec2 {
    let s = lat.to_radians().sin();
    let y = 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI);
    DVec2::new((lon + 180.0) / 360.0, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference values are from PROJ.
    #[test]
    fn projections_match_proj() {
        for (lat, lon, feet, meters) in [
            (
                39.8561,
                -104.6737,
                [3231985.978, 1737772.362],
                [527911.275, 4411836.859],
            ),
            (
                40.0150,
                -105.2705,
                [3064287.334, 1794685.402],
                [476915.239, 4429457.113],
            ),
        ] {
            let p = state_plane(lat, lon);
            assert!(p.distance(feet.into()) < 0.05);
            assert!(utm(lat, lon).distance(meters.into()) < 0.05);
            assert!(from_state_plane(p).distance(geo::project(lat, lon)) < 0.01);
        }
    }
}
