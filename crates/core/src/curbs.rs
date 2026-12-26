//! Curbs measured from aerial photos, where buses pull in at an angle or the
//! lanes do not reach the real curb.

use std::sync::LazyLock;

use anyhow::Result;
use glam::DVec2;
use serde::Deserialize;

use crate::geo::project;
use crate::world::Surface;

/// A curb which replaces the edge of the lanes.
#[derive(Clone, Debug)]
pub struct Curb {
    /// The face of the curb, with the pavement at the left.
    pub line: Vec<DVec2>,
    /// Meters paved at the left, and raised at the right.
    pub road: f64,
    pub walk: f64,
    pub surface: Surface,
}

impl Curb {
    /// The strip on one side of the line, `width` meters wide; positive to the
    /// left.
    fn strip(&self, width: f64) -> Vec<DVec2> {
        let (Some(&a), Some(&b)) = (self.line.first(), self.line.last()) else {
            return vec![];
        };
        let across = (b - a).normalize_or_zero().perp() * width;
        let mut ring = self.line.clone();
        ring.extend([b + across, a + across]);
        ring
    }

    /// Meters from the curb to `p`, negative on the pavement, within the strips
    /// on both sides.
    pub fn beyond(&self, p: DVec2) -> Option<f64> {
        let (&a, &b) = (self.line.first()?, self.line.last()?);
        let along = (b - a).try_normalize()?;
        let (s, t) = ((p - a).dot(along), along.perp_dot(p - a));
        if !(0.0..=a.distance(b)).contains(&s) {
            return None;
        }
        let w = self
            .line
            .windows(2)
            .find(|w| (w[0] - a).dot(along) <= s && s <= (w[1] - a).dot(along))?;
        let d = w[1] - w[0];
        let side = d.perp_dot(p - w[0]) / d.length();
        let within = (-self.walk..=self.road).contains(&t);
        within.then_some(-side)
    }

    pub fn paved(&self) -> Vec<DVec2> {
        self.strip(self.road)
    }

    pub fn raised(&self) -> Vec<DVec2> {
        self.strip(-self.walk)
    }
}

/// Where a bus stands at an angle to the street.
#[derive(Clone, Debug)]
pub struct Bay {
    pub stop_id: String,
    /// Middle of the front bumper.
    pub front: DVec2,
    /// The way the bus faces.
    pub along: DVec2,
    /// Pole with the gate's letter.
    pub sign: DVec2,
    /// A point on the lane past the bay, where the published lines of buses run
    /// elsewhere.
    pub lane: Option<DVec2>,
}

impl Bay {
    /// Point which the front of a bus stops 0.9 m short of, as at a sign.
    pub fn mark(&self) -> DVec2 {
        self.front + self.along * 0.9
    }
}

/// Pavement of one kind which reaches past the lanes, e.g., into a junction.
#[derive(Clone, Debug)]
pub struct Slab {
    pub ring: Vec<DVec2>,
    pub surface: Surface,
}

#[derive(Clone, Debug, Default)]
pub struct Curbs {
    pub curbs: Vec<Curb>,
    pub slabs: Vec<Slab>,
    pub bays: Vec<Bay>,
}

#[derive(Deserialize)]
struct File {
    curb: Vec<RawCurb>,
    slab: Vec<RawSlab>,
    bay: Vec<RawBay>,
}

#[derive(Deserialize)]
struct RawCurb {
    line: Vec<[f64; 2]>,
    road: f64,
    walk: f64,
    surface: Surface,
}

#[derive(Deserialize)]
struct RawSlab {
    ring: Vec<[f64; 2]>,
    surface: Surface,
}

#[derive(Deserialize)]
struct RawBay {
    stop_id: String,
    front: [f64; 2],
    heading: f64,
    sign: [f64; 2],
    lane: Option<[f64; 2]>,
}

fn load() -> Result<Curbs> {
    let file: File = crate::assets::load("network/curbs.toml")?;
    let at = |p: [f64; 2]| project(p[0], p[1]);
    Ok(Curbs {
        curbs: file
            .curb
            .into_iter()
            .map(|c| Curb {
                line: c.line.into_iter().map(at).collect(),
                road: c.road,
                walk: c.walk,
                surface: c.surface,
            })
            .collect(),
        slabs: file
            .slab
            .into_iter()
            .map(|s| Slab {
                ring: s.ring.into_iter().map(at).collect(),
                surface: s.surface,
            })
            .collect(),
        bays: file
            .bay
            .into_iter()
            .map(|b| {
                let h = b.heading.to_radians();
                Bay {
                    stop_id: b.stop_id,
                    front: at(b.front),
                    along: DVec2::new(h.sin(), h.cos()),
                    sign: at(b.sign),
                    lane: b.lane.map(at),
                }
            })
            .collect(),
    })
}

/// Every measured curb and bay, from `assets/network/curbs.toml`.
pub fn measured() -> &'static Curbs {
    static CURBS: LazyLock<Curbs> =
        LazyLock::new(|| load().expect("assets/network/curbs.toml is in the program"));
    &CURBS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_lies_beside_the_curb() {
        let curb = Curb {
            line: vec![DVec2::ZERO, DVec2::new(5.0, -1.0), DVec2::new(10.0, 0.0)],
            road: 3.0,
            walk: 2.0,
            surface: Surface::Concrete,
        };
        assert_eq!(
            curb.paved()[3..],
            [DVec2::new(10.0, 3.0), DVec2::new(0.0, 3.0)]
        );
        assert!(curb.beyond(DVec2::new(5.0, 0.0)).unwrap() < 0.0);
        assert!(curb.beyond(DVec2::new(5.0, -1.5)).unwrap() > 0.0);
        assert_eq!(curb.beyond(DVec2::new(5.0, 4.0)), None);
        assert_eq!(
            curb.raised()[3..],
            [DVec2::new(10.0, -2.0), DVec2::new(0.0, -2.0)]
        );
    }

    #[test]
    fn the_file_parses() {
        load().unwrap();
    }
}
