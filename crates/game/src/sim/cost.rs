//! Where the simulation spends time.

use std::time::Instant;

pub const PARTS: [&str; 7] = [
    "vehicle",
    "contacts",
    "traffic",
    "riders",
    "rules",
    "autopilot",
    "world",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Vehicle,
    Contacts,
    Traffic,
    Riders,
    Rules,
    Autopilot,
    World,
}

/// Seconds spent in each part since the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Costs(pub [f64; PARTS.len()]);

impl Costs {
    /// Charges the time since `mark` to a part, and moves the mark.
    pub fn charge(&mut self, part: Part, mark: &mut Instant) {
        let now = Instant::now();
        self.0[part as usize] += (now - *mark).as_secs_f64();
        *mark = now;
    }
}
