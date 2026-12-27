//! Underpasses for people on foot and on bicycles, measured from aerial photos
//! and plans.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Result, ensure};
use glam::DVec2;
use serde::Deserialize;

use crate::geo::project;

/// Open ground at the height of the paths below, at one end of a tunnel.
#[derive(Clone, Debug)]
pub struct Court {
    pub ring: Vec<DVec2>,
    /// Heights of the ground at the corners.  Empty where the ground is as low as
    /// the paths.
    pub z: Vec<f64>,
    /// Whether upright walls stand around the court, instead of banks where
    /// there is room.
    pub walled: bool,
    pub paved: bool,
}

/// Steps which OpenStreetMap leaves out.
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    /// Foot and head.
    pub ends: [DVec2; 2],
    pub z: [f64; 2],
    pub width: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Underpass {
    /// Widths of ways in OpenStreetMap.
    pub widths: HashMap<i64, f64>,
    /// Ways which OpenStreetMap calls tunnels, though the ground above is open.
    pub open: Vec<i64>,
    pub courts: Vec<Court>,
    pub steps: Vec<Steps>,
}

#[derive(Deserialize)]
struct File {
    underpass: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    open: Vec<i64>,
    #[serde(default)]
    width: Vec<RawWidth>,
    #[serde(default)]
    court: Vec<RawCourt>,
    #[serde(default)]
    steps: Vec<RawSteps>,
}

#[derive(Deserialize)]
struct RawWidth {
    way: i64,
    meters: f64,
}

#[derive(Deserialize)]
struct RawCourt {
    ring: Vec<Vec<f64>>,
    #[serde(default)]
    walled: bool,
    #[serde(default)]
    paved: bool,
}

#[derive(Deserialize)]
struct RawSteps {
    foot: [f64; 2],
    head: [f64; 2],
    z: [f64; 2],
    width: f64,
}

fn load() -> Result<Vec<Underpass>> {
    let file: File = crate::assets::load("network/underpasses.toml")?;
    let at = |p: [f64; 2]| project(p[0], p[1]);
    for c in file.underpass.iter().flat_map(|u| &u.court) {
        let same = |n| c.ring.iter().all(|p| p.len() == n);
        ensure!(
            same(2) || same(3),
            "a court with heights at some corners only"
        );
    }
    let measured = |u: Raw| Underpass {
        open: u.open,
        widths: u.width.into_iter().map(|w| (w.way, w.meters)).collect(),
        courts: u
            .court
            .into_iter()
            .map(|c| Court {
                ring: c.ring.iter().map(|p| at([p[0], p[1]])).collect(),
                z: c.ring.iter().filter_map(|p| p.get(2).copied()).collect(),
                walled: c.walled,
                paved: c.paved,
            })
            .collect(),
        steps: u
            .steps
            .into_iter()
            .map(|s| Steps {
                ends: [s.foot, s.head].map(at),
                z: s.z,
                width: s.width,
            })
            .collect(),
    };
    Ok(file.underpass.into_iter().map(measured).collect())
}

/// Every entry of `assets/network/underpasses.toml`.
pub fn measured() -> &'static [Underpass] {
    static KNOWN: LazyLock<Vec<Underpass>> =
        LazyLock::new(|| load().expect("assets/network/underpasses.toml is in the program"));
    &KNOWN
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_file_parses() {
        super::load().unwrap();
    }
}
