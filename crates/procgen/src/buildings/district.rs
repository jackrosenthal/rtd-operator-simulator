//! Neighborhoods, by what was built when.

use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum District {
    /// Office towers.
    Downtown,
    /// Lower Downtown's brick warehouses.
    LoDo,
    /// New blocks around Union Station.
    UnionStation,
    /// River North: warehouses turned to breweries and apartments.
    RiNo,
    /// Brick apartments and mansions.
    CapitolHill,
    /// Denver before 1945: squares, bungalows, and Tudors.
    Prewar,
    /// Ranch houses and strip malls, 1945 to 1975.
    Midcentury,
    /// Subdivisions since 1975.
    Suburb,
    BoulderCore,
    Campus,
    Foothills,
}

/// Whether the City of Boulder looks after the signals and signs.
pub fn in_boulder(p: Vec2) -> bool {
    p.distance(Vec2::new(-22_800.0, 29_000.0)) < 6500.0
}

/// Night light over a world position, for `Environment::city_glow`.
pub fn city_glow(p: Vec2) -> f32 {
    let near =
        |x, y, reach: f32| 1.0 / (1.0 + p.distance_squared(Vec2::new(x, y)) / (reach * reach));
    let sum = near(900.0, -800.0, 15_000.0).max(0.7 * near(-23_300.0, 29_000.0, 5000.0));
    // The foothills hide the cities from the canyons.
    let edge = if p.y > 20_000.0 { -25_000.0 } else { -20_500.0 };
    let east = ((p.x - edge) / 1000.0 + 1.0).clamp(0.0, 1.0);
    sum * (0.05 + 0.95 * east)
}

/// Classifies a world position in meters.
pub fn district(p: Vec2) -> District {
    use District::*;
    let within = |x: [f32; 2], y: [f32; 2]| p.x > x[0] && p.x < x[1] && p.y > y[0] && p.y < y[1];
    // Boulder.
    if p.x < -14_000.0 && p.y > 20_000.0 {
        if p.x < -25_400.0 {
            return Foothills;
        }
        if within([-24_400.0, -22_900.0], [28_900.0, 30_300.0]) {
            return BoulderCore;
        }
        // Northeast of Broadway, which runs diagonally past the campus.
        let past = (p - Vec2::new(-23_644.0, 28_661.0)).dot(Vec2::new(1159.0, 1133.0));
        if past > 0.0 && within([-23_800.0, -22_080.0], [27_500.0, 28_930.0]) {
            return Campus;
        }
        let center = p.distance(Vec2::new(-23_700.0, 29_400.0));
        return if center < 1700.0 {
            Prewar
        } else if center < 5200.0 {
            Midcentury
        } else {
            Suburb
        };
    }
    if p.x < -19_500.0 {
        return Foothills;
    }
    // Downtown's grid follows Cherry Creek: `a` runs up the numbered streets,
    // and `s` runs from Wynkoop Street toward Broadway.
    let q = p - Vec2::new(23.0, 15.0);
    let (a, s) = (
        q.dot(Vec2::new(0.716, 0.698)),
        q.dot(Vec2::new(0.698, -0.716)),
    );
    if (-470.0..620.0).contains(&a) {
        if (-650.0..-25.0).contains(&s) {
            return UnionStation;
        }
        if (-25.0..425.0).contains(&s) {
            return LoDo;
        }
    }
    if (620.0..3600.0).contains(&a) && (-600.0..620.0).contains(&s) {
        return RiNo;
    }
    if (-560.0..900.0).contains(&a) && s >= 425.0 && p.x < 1100.0 && p.y > -1420.0
        || within([1080.0, 1500.0], [-1400.0, -650.0])
    {
        return Downtown;
    }
    if within([1080.0, 3300.0], [-3050.0, -250.0]) {
        return CapitolHill;
    }
    // Central Park, on the old airport.
    if within([6300.0, 11_500.0], [600.0, 6000.0]) {
        return Suburb;
    }
    let out = p.distance(Vec2::new(1000.0, -1500.0));
    if out < 6200.0 {
        Prewar
    } else if out < 12_000.0 {
        Midcentury
    } else {
        Suburb
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtd_core::geo::project;

    #[test]
    fn known_places_fall_in_their_districts() {
        for (lat, lon, d) in [
            (39.7503, -104.9990, District::LoDo),        // 16th & Blake
            (39.7475, -104.9930, District::Downtown),    // 17th & Curtis
            (39.7345, -104.9790, District::CapitolHill), // 11th & Pennsylvania
            (39.7640, -104.9800, District::RiNo),        // 30th & Larimer
            (40.0174, -105.2797, District::BoulderCore), // Pearl Street
            (40.0076, -105.2700, District::Campus),
            (39.7401, -104.9300, District::Prewar), // East Colfax
            (39.5800, -104.8770, District::Suburb),
        ] {
            assert_eq!(district(project(lat, lon).as_vec2()), d, "{lat}, {lon}");
        }
    }
}
