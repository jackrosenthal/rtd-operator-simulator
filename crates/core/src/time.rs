use std::fmt;

use serde::{Deserialize, Serialize};

/// Seconds since the start of the service day (GTFS convention: noon minus
/// 12 hours).  Trips after midnight exceed 86400.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct ServiceTime(pub i32);

impl ServiceTime {
    pub fn hms(h: i32, m: i32, s: i32) -> Self {
        Self(h * 3600 + m * 60 + s)
    }

    /// Accepts `H:MM:SS` with hours past 24.
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().split(':').map(|p| p.parse::<i32>().ok());
        let t = Self::hms(it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(t)
    }

    /// When a 3-Hour Pass sold now ends.
    pub fn pass_expiry(self) -> Self {
        self + 3 * 3600
    }
}

impl fmt::Display for ServiceTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0.rem_euclid(86_400);
        write!(f, "{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

impl std::ops::Add<i32> for ServiceTime {
    type Output = Self;
    fn add(self, secs: i32) -> Self {
        Self(self.0 + secs)
    }
}

impl std::ops::Sub for ServiceTime {
    type Output = i32;
    fn sub(self, o: Self) -> i32 {
        self.0 - o.0
    }
}
