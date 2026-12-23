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
}

impl Comfort {
    pub(crate) fn update(&mut self, longitudinal: f64, lateral: f64, vertical: f64) {
        // One-pole filters: 4 Hz for acceleration and 2 Hz for jerk, below
        // which standing passengers respond.
        let accel = 1.0 - (-std::f64::consts::TAU * 4.0 * DT).exp();
        let jerk = 1.0 - (-std::f64::consts::TAU * 2.0 * DT).exp();
        let (long0, lat0) = (self.longitudinal, self.lateral);
        self.longitudinal += (longitudinal - long0) * accel;
        self.lateral += (lateral - lat0) * accel;
        self.vertical += (vertical - self.vertical) * accel;
        self.longitudinal_jerk +=
            ((self.longitudinal - long0) / DT - self.longitudinal_jerk) * jerk;
        self.lateral_jerk += ((self.lateral - lat0) / DT - self.lateral_jerk) * jerk;
    }
}
