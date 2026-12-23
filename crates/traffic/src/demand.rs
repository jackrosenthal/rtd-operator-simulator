use crate::drive::Temper;

/// What the sky and the road surface do to traffic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// 0 to 1.
    pub rain: f64,
    pub snow: f64,
    /// Share of the pavement under snow, and under ice.
    pub snow_cover: f64,
    pub ice: f64,
    /// Meters.
    pub visibility: f64,
    /// 0 at night to 1 in full daylight.
    pub daylight: f64,
    /// Degrees Celsius.
    pub temperature: f64,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            rain: 0.0,
            snow: 0.0,
            snow_cover: 0.0,
            ice: 0.0,
            visibility: 20_000.0,
            daylight: 1.0,
            temperature: 15.0,
        }
    }
}

impl Weather {
    /// Fraction of the dry speed which drivers choose.
    pub fn pace(&self) -> f64 {
        let surface = 1.0 - 0.08 * self.rain.min(1.0) - 0.35 * self.snow_cover - 0.45 * self.ice;
        let sight = (self.visibility / 400.0).clamp(0.4, 1.0);
        (surface - 0.1 * self.snow).clamp(0.35, 1.0).min(sight)
    }

    /// Braking which the tires give, in m/s2.
    pub fn grip(&self) -> f64 {
        let dry = 7.5 - 2.5 * self.rain.min(1.0);
        let snowy = dry + (2.6 - dry) * self.snow_cover.min(1.0);
        snowy + (1.2 - snowy) * self.ice.min(1.0)
    }

    /// How a driver adapts to the road: more distance, and a lighter foot.
    pub(crate) fn adapt(&self, t: &Temper) -> Temper {
        let grip = self.grip();
        // From 0 on a dry road to 1 on ice.
        let slick = ((7.5 - grip) / 6.3).clamp(0.0, 1.0);
        let care = if t.careless { 0.4 } else { 1.0 };
        Temper {
            headway: t.headway * (1.0 + 1.1 * slick * care),
            standoff: t.standoff + 1.5 * slick * care,
            brake: t.brake.min(grip * if t.careless { 0.8 } else { 0.5 }),
            accel: t.accel.min(grip * 0.5),
            margin: t.margin * (1.0 + 0.8 * slick * care),
            ..*t
        }
    }

    /// Whether drivers use headlights.
    pub fn dark(&self) -> bool {
        self.daylight < 0.35 || self.rain > 0.2 || self.snow > 0.1 || self.visibility < 800.0
    }
}
