//! Date, place, and weather, and the positions of the sun and moon.

use glam::{DMat3, DVec3, Vec2, Vec3};

/// What the sky looks like and what falls out of the sky.
#[derive(Clone, Debug)]
pub struct Environment {
    /// Seconds since 1970 UTC.  Moves the sun, moon, and stars.
    pub unix_time: f64,
    /// Degrees.
    pub latitude: f64,
    pub longitude: f64,
    pub weather: Weather,
    /// Stops added to the automatic exposure.
    pub exposure: f32,
    /// Share of building windows lit after dark, 0..1.
    pub windows_lit: f32,
    /// Light that the metro area adds to the night around the camera: 1
    /// downtown, 0 in the mountains.
    pub city_glow: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Weather {
    /// 0 clear, 0.5 scattered cumulus, 1 overcast.
    pub clouds: f32,
    /// Thin high cloud, 0..1.
    pub cirrus: f32,
    /// Meters at which a dark object keeps 5% of its contrast.  The Front
    /// Range has 250 km on its clearest days, 40 to 110 km on most days, and
    /// less in smoke.
    pub visibility: f32,
    /// Falling now, 0..1: 1 is a downpour.
    pub rain: f32,
    /// Falling now, 0..1: 1 is a blizzard.
    pub snow: f32,
    /// How wet surfaces are, 0..1.  Puddles form above 0.5.
    pub wetness: f32,
    /// Settled snow, 0..1; 1 covers the grass and roofs.  Skips decals and
    /// materials which are `plowed`.
    pub snow_cover: f32,
    /// Meters per second, east and north.
    pub wind: Vec2,
}

impl Default for Weather {
    fn default() -> Self {
        Self::clear()
    }
}

impl Weather {
    pub fn clear() -> Self {
        Self {
            clouds: 0.2,
            cirrus: 0.3,
            visibility: 250_000.0,
            rain: 0.0,
            snow: 0.0,
            wetness: 0.0,
            snow_cover: 0.0,
            wind: Vec2::new(2.5, 1.0),
        }
    }

    pub fn overcast() -> Self {
        Self {
            clouds: 1.0,
            visibility: 100_000.0,
            ..Self::clear()
        }
    }

    pub fn raining(amount: f32) -> Self {
        Self {
            clouds: 0.95,
            visibility: falling_visibility(amount, 4_000.0),
            rain: amount,
            wetness: 0.6 + 0.4 * amount,
            ..Self::clear()
        }
    }

    pub fn snowing(amount: f32) -> Self {
        Self {
            clouds: 1.0,
            visibility: falling_visibility(amount, 800.0),
            snow: amount,
            wetness: 0.3,
            snow_cover: 0.8,
            ..Self::clear()
        }
    }

    /// Whether the clouds hide the sun and the moon everywhere.
    /// `cloud_shadow_main` in `sky.wgsl` lets the light fade before.
    pub fn closed(&self) -> bool {
        self.clouds >= 0.95
    }
}

/// From an overcast day's visibility at 0 to `heaviest` at 1.
fn falling_visibility(amount: f32, heaviest: f32) -> f32 {
    let dry = Weather::overcast().visibility;
    dry * heaviest / (heaviest + (dry - heaviest) * amount)
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            unix_time: utc(2026, 6, 21, 19.0),
            latitude: 39.7527,
            longitude: -105.0,
            weather: Weather::clear(),
            exposure: 0.0,
            windows_lit: 0.45,
            city_glow: 1.0,
        }
    }
}

/// Seconds since 1970 for a UTC date and fractional hour.  Denver is UTC-7,
/// or UTC-6 under daylight saving time.
pub fn utc(year: i32, month: u32, day: u32, hour: f64) -> f64 {
    // Days from civil, by Howard Hinnant.
    let y = (year - (month <= 2) as i32) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month as i64 + 9) % 12) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as f64 * 86_400.0 + hour * 3600.0
}

/// Directions toward the sun and moon in world axes.
#[derive(Clone, Copy, Debug)]
pub struct Celestial {
    pub sun: Vec3,
    pub moon: Vec3,
    /// 0 new to 1 full.
    pub moon_phase: f32,
    /// Rotates equatorial directions (x toward the vernal equinox, z toward
    /// the north celestial pole) into the world.
    pub stars: DMat3,
}

impl Environment {
    /// How far Denver's bluegrass has turned to straw, from 0 to 1.  Lawns
    /// fade from November into December, and green up around April.
    pub(crate) fn dormant(&self) -> f32 {
        // Right to within a day.
        let day = (self.unix_time / 86_400.0).rem_euclid(365.25) as f32;
        let ramp = |a: f32, b: f32| ((day - a) / (b - a)).clamp(0.0, 1.0);
        1.0 - ramp(85.0, 118.0) * (1.0 - ramp(300.0, 345.0))
    }

    /// Sun to about 0.01 degrees and moon to about 0.3 degrees, by the
    /// Astronomical Almanac's low-precision formulas.
    pub fn celestial(&self) -> Celestial {
        let d = self.unix_time / 86_400.0 - 10_957.5;
        let t = d / 36_525.0;
        let sin = |deg: f64| deg.to_radians().sin();
        let cos = |deg: f64| deg.to_radians().cos();
        let g = 357.528 + 0.985_600_3 * d;
        let sun_lon = 280.460 + 0.985_647_4 * d + 1.915 * sin(g) + 0.020 * sin(2.0 * g);
        let obliquity = (23.439 - 0.000_000_4 * d).to_radians();

        let moon_lon = 218.32 + 481_267.881 * t + 6.29 * sin(135.0 + 477_198.87 * t)
            - 1.27 * sin(259.3 - 413_335.36 * t)
            + 0.66 * sin(235.7 + 890_534.22 * t)
            + 0.21 * sin(269.9 + 954_397.74 * t)
            - 0.19 * sin(357.5 + 35_999.05 * t)
            - 0.11 * sin(186.5 + 966_404.03 * t);
        let moon_lat = 5.13 * sin(93.3 + 483_202.02 * t) + 0.28 * sin(228.2 + 960_400.89 * t)
            - 0.28 * sin(318.3 + 6_003.15 * t)
            - 0.17 * sin(217.6 - 407_332.21 * t);

        let equatorial = |lon: f64, lat: f64| {
            let e = DVec3::new(cos(lon) * cos(lat), sin(lon) * cos(lat), sin(lat));
            DVec3::new(
                e.x,
                e.y * obliquity.cos() - e.z * obliquity.sin(),
                e.y * obliquity.sin() + e.z * obliquity.cos(),
            )
        };
        let sidereal = (280.460_618_37 + 360.985_647_366_29 * d + self.longitude).to_radians();
        let lat = self.latitude.to_radians();
        // Columns are the world directions of the equatorial axes.
        let (st, ct) = sidereal.sin_cos();
        let (sl, cl) = lat.sin_cos();
        let stars = DMat3::from_cols(
            DVec3::new(-st, -sl * ct, cl * ct),
            DVec3::new(ct, -sl * st, cl * st),
            DVec3::new(0.0, cl, sl),
        );
        let sun = stars * equatorial(sun_lon, 0.0);
        // The moon is near enough for parallax: up to 0.95 degrees.
        let moon = (stars * equatorial(moon_lon, moon_lat) - DVec3::Z / 60.3).normalize();
        let phase = 0.5 * (1.0 - sun.dot(moon));
        Celestial {
            sun: sun.normalize().as_vec3(),
            moon: moon.as_vec3(),
            moon_phase: phase as f32,
            stars,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(unix_time: f64) -> Celestial {
        Environment {
            unix_time,
            ..Default::default()
        }
        .celestial()
    }

    #[test]
    fn unix_time_matches_known_dates() {
        assert_eq!(utc(1970, 1, 1, 0.0), 0.0);
        assert_eq!(utc(2000, 2, 29, 12.0), 951_825_600.0);
    }

    #[test]
    fn sun_height_at_the_solstices() {
        // Solar noon in Denver on the June solstice is 13:02 MDT, at
        // altitude 90 - 39.75 + 23.44.
        let alt = at(utc(2026, 6, 21, 19.03)).sun.z.asin().to_degrees();
        assert!((alt - 73.69).abs() < 0.1, "{alt}");
        let alt = at(utc(2026, 12, 21, 18.97)).sun.z.asin().to_degrees();
        assert!((alt - 26.81).abs() < 0.1, "{alt}");
    }

    #[test]
    fn sun_sets_in_the_west() {
        // Denver sunset on the March equinox is about 19:11 MDT.
        let sun = at(utc(2026, 3, 21, 1.18)).sun;
        assert!(sun.z.abs() < 0.02 && sun.x < -0.99, "{sun}");
    }

    #[test]
    fn moon_is_full_at_an_eclipse() {
        // Total lunar eclipse of 3 March 2026, 11:33 UTC.
        assert!(at(utc(2026, 3, 3, 11.56)).moon_phase > 0.998);
        // Total solar eclipse of 12 August 2026, 17:46 UTC.
        assert!(at(utc(2026, 8, 12, 17.77)).moon_phase < 0.002);
    }
}
