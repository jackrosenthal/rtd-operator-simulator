use crate::DT;

/// Ride quality at the passenger cabin, in m/s² and m/s³.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Comfort {
    pub longitudinal: f64,
    /// Felt by a passenger: excludes the part a banked road or canted track
    /// balances.  Positive toward the left.
    pub lateral: f64,
    /// Excludes gravity.
    pub vertical: f64,
    pub longitudinal_jerk: f64,
    pub lateral_jerk: f64,
    /// Set for the one step in which a harsh event begins.
    pub harsh: Option<HarshEvent>,
    /// The event which the ride has not settled from.
    ongoing: Option<HarshEvent>,
}

/// Motion which throws a standing passenger off balance.
///
/// The limits equal the `harsh` bands in `assets/service/operating_rules.toml`.
/// Passengers in `rtd-passengers` already stagger from 1.8 m/s².
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarshEvent {
    Acceleration,
    Braking,
    Cornering,
    /// A jolt along the vehicle.
    Jerk,
}

impl HarshEvent {
    /// In m/s², or m/s³ for jerk.
    pub const fn limit(self) -> f64 {
        match self {
            Self::Acceleration | Self::Cornering => 2.0,
            Self::Braking => 2.5,
            Self::Jerk => 5.0,
        }
    }
}

/// Speed in m/s below which the vehicle counts as coming to rest.
const REST: f64 = 0.15;

impl Comfort {
    pub(crate) fn update(&mut self, speed: f64, longitudinal: f64, lateral: f64, vertical: f64) {
        // One-pole filters at 2 Hz, below which standing passengers respond.
        let share = 1.0 - (-std::f64::consts::TAU * 2.0 * DT).exp();
        let (long0, lat0) = (self.longitudinal, self.lateral);
        self.longitudinal += (longitudinal - long0) * share;
        self.lateral += (lateral - lat0) * share;
        self.vertical += (vertical - self.vertical) * share;
        // The last deceleration of any stop ends at once.  At full weight, even
        // a stop at 0.7 m/s² would count as harsh; at half weight, the limit is
        // near 1.4 m/s².
        let weight = if speed.abs() < REST { 0.5 } else { 1.0 };
        self.longitudinal_jerk +=
            (weight * (self.longitudinal - long0) / DT - self.longitudinal_jerk) * share;
        self.lateral_jerk += ((self.lateral - lat0) / DT - self.lateral_jerk) * share;

        let level = |event: HarshEvent| {
            let value = match event {
                HarshEvent::Acceleration => self.longitudinal,
                HarshEvent::Braking => -self.longitudinal,
                HarshEvent::Cornering => self.lateral.abs(),
                HarshEvent::Jerk => self.longitudinal_jerk.abs(),
            };
            value / event.limit()
        };
        use HarshEvent::*;
        self.harsh = None;
        if self.ongoing.is_some_and(|event| level(event) < 0.7) {
            self.ongoing = None;
        }
        if self.ongoing.is_none() {
            self.harsh = [Acceleration, Braking, Cornering, Jerk]
                .into_iter()
                .find(|&event| level(event) > 1.0);
            self.ongoing = self.harsh;
        }
    }
}
