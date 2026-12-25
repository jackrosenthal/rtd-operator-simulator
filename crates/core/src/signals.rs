//! Curated facts about traffic signals, and poles measured from aerial photos.

use std::sync::LazyLock;

use anyhow::Result;
use glam::DVec2;
use serde::Deserialize;

use crate::assets;
use crate::geo::project;

#[derive(Clone, Copy, Debug)]
pub struct Pole {
    pub at: DVec2,
    /// The way the heads over the street face.
    pub facing: DVec2,
    /// Meters within which the pole replaces a guessed one that faces the same
    /// way.
    pub reach: f64,
}

#[derive(Deserialize)]
struct File {
    signal: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    pole: [f64; 2],
    facing: f64,
    #[serde(default = "reach")]
    reach: f64,
}

fn reach() -> f64 {
    8.0
}

fn load() -> Result<Vec<Pole>> {
    let file: File = assets::load("network/signals.toml")?;
    let poles = file.signal.into_iter().map(|s| {
        let h = s.facing.to_radians();
        Pole {
            at: project(s.pole[0], s.pole[1]),
            facing: DVec2::new(h.sin(), h.cos()),
            reach: s.reach,
        }
    });
    Ok(poles.collect())
}

/// Every measured pole, from `assets/network/signals.toml`.
pub fn measured() -> &'static [Pole] {
    static POLES: LazyLock<Vec<Pole>> =
        LazyLock::new(|| load().expect("assets/network/signals.toml is in the program"));
    &POLES
}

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

#[cfg(test)]
mod tests {
    #[test]
    fn the_file_parses() {
        super::load().unwrap();
    }
}
