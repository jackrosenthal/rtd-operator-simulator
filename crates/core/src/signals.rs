//! Curated facts about traffic signals.

use glam::DVec2;
use serde::Deserialize;

use crate::assets;

/// `assets/traffic/signals.toml`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SignalFacts {
    pub priority: Vec<Priority>,
    /// Bus priority signals, which let a bus go first.
    pub bus_signals: Vec<Priority>,
}

impl SignalFacts {
    /// Empty when the file is missing.
    pub fn load() -> Self {
        assets::load("traffic/signals.toml").unwrap_or_else(|e| {
            tracing::warn!("no signal facts: {e:#}");
            Self::default()
        })
    }
}

/// Approaches of an intersection where buses have priority.
#[derive(Clone, Debug, Deserialize)]
pub struct Priority {
    pub streets: [String; 2],
    /// Compass directions of travel, e.g., `N` or `NW`.
    pub approaches: Vec<String>,
    /// Only for these routes.
    #[serde(default)]
    pub routes: Vec<String>,
}

impl Priority {
    /// Whether the intersection joins streets with these names.
    pub fn names(&self, streets: &[&str]) -> bool {
        let known = |s: &String| streets.iter().any(|n| n.contains(s.as_str()));
        self.streets.iter().all(known)
    }

    /// Whether priority applies to traffic heading along a unit vector.
    pub fn serves(&self, heading: DVec2) -> bool {
        self.approaches.iter().any(|a| {
            let part = |c: char, d: DVec2| if a.contains(c) { d } else { DVec2::ZERO };
            let d = part('N', DVec2::Y)
                + part('S', -DVec2::Y)
                + part('E', DVec2::X)
                + part('W', -DVec2::X);
            d.normalize_or_zero().dot(heading) > 0.7
        })
    }
}
