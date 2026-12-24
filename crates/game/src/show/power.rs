//! Whether a laptop runs on its battery.

use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Battery {
    in_use: bool,
    checked: Option<Instant>,
}

impl Battery {
    pub fn in_use(&self) -> bool {
        self.in_use
    }

    pub fn check(&mut self) {
        if self.checked.is_none_or(|t| t.elapsed() > EVERY) {
            self.checked = Some(Instant::now());
            self.in_use = discharging();
        }
    }
}

/// Only Linux tells.  Batteries of mice and phones do not count.
fn discharging() -> bool {
    let Ok(supplies) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    supplies.flatten().any(|s| {
        let read = |name: &str| std::fs::read_to_string(s.path().join(name)).unwrap_or_default();
        read("type").trim() == "Battery"
            && read("scope").trim() != "Device"
            && read("status").trim() == "Discharging"
    })
}
