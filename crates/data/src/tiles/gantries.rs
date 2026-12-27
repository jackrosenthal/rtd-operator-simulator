//! Sign bridges measured over US 36 and McCaslin Boulevard.

use anyhow::{Context, Result};
use glam::DVec2;
use rtd_core::geo::project;
use rtd_core::world::{
    BridgePanel, LaneKind, PanelColor, PanelFace, PropKind, Side, SignBridge, SignColumn,
};
use serde::Deserialize;
use tracing::warn;

use super::Env;
use crate::geom;

#[derive(Deserialize)]
struct Survey {
    bridge: Vec<Bridge>,
}

#[derive(Deserialize)]
pub struct Bridge {
    beam: [[f64; 2]; 2],
    posts: Vec<f64>,
    height: f64,
    #[serde(default)]
    truss: bool,
    signs: Vec<Sign>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Bound {
    #[serde(alias = "northbound")]
    Eastbound,
    #[serde(alias = "southbound")]
    Westbound,
}

#[derive(Deserialize)]
struct Sign {
    at: f32,
    width: Option<f32>,
    faces: Bound,
    #[serde(flatten)]
    face: Face,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Face {
    Guide {
        #[serde(default)]
        color: PanelColor,
        rows: Vec<String>,
        arrow: Option<Side>,
        strip: Option<String>,
        tab: Option<String>,
    },
    Split {
        columns: Vec<SignColumn>,
    },
    Toll {
        prices: Vec<[String; 2]>,
    },
    Board,
    Catwalk,
    Lane {
        #[serde(default)]
        hung: bool,
    },
    Shoulder {
        #[serde(default)]
        hung: bool,
    },
    Camera,
    Reader,
}

pub fn load() -> Result<Vec<Bridge>> {
    let survey: Survey =
        toml::from_str(include_str!("../../../../assets/scenery/sign-bridges.toml"))
            .context("reading sign-bridges.toml")?;
    Ok(survey.bridge)
}

impl Bridge {
    fn ends(&self) -> [DVec2; 2] {
        self.beam.map(|[lat, lon]| project(lat, lon))
    }

    /// Whether a guide sign here already tells the drivers whom `facing`
    /// faces what one at `p` would.
    pub fn covers(&self, p: DVec2, facing: DVec2) -> bool {
        let [a, b] = self.ends();
        let eastbound = -geom::left(b - a).normalize_or(DVec2::X);
        geom::seg_dist(p, a, b).0 < 60.0
            && self.signs.iter().any(|s| {
                let n = match s.faces {
                    Bound::Eastbound => eastbound,
                    Bound::Westbound => -eastbound,
                };
                matches!(s.face, Face::Guide { .. } | Face::Split { .. }) && n.dot(facing) > 0.7
            })
    }

    /// Where the bridge stands, the way the eastbound signs face, and the
    /// bridge as measured from there.
    pub fn place(self, env: &Env) -> (DVec2, f64, DVec2, PropKind) {
        let [a, b] = self.ends();
        let along = (b - a).normalize_or(DVec2::X);
        let length = a.distance(b);
        // The map's lanes can lie over a post which stands beside them.  Where
        // the whole median is paved, posts stand in the barrier, which runs
        // midway between the lanes.
        let clear = |at: f64| {
            let open = |s: &f64| !env.on_street(a + along * s, 0.35);
            let room = |s: &f64| lane_room(env, a + along * s);
            let tries = (0..=12).flat_map(|k| [0.25, -0.25].map(|d| at + d * f64::from(k)));
            tries.clone().find(open).unwrap_or_else(|| {
                let s = tries.max_by(|s, t| room(s).total_cmp(&room(t)));
                let s = s.unwrap_or(at);
                if room(&s) < 0.5 {
                    let p = a + along * s;
                    warn!(x = p.x, y = p.y, "post of a sign bridge stands in a lane");
                }
                s
            })
        };
        let posts: Vec<f64> = self.posts.iter().map(|&at| clear(at)).collect();
        let first = posts[0];
        let panels: Vec<BridgePanel> = self
            .signs
            .into_iter()
            .map(|s| s.panel(first as f32))
            .collect();
        // A beam without a post at an end stops behind the last panel.
        let end = |end: f64, side: f64| {
            let post = self.posts.iter().position(|at| (at - end).abs() < 0.3);
            post.map_or_else(
                || {
                    let edge =
                        |p: &BridgePanel| f64::from(p.at) * side + f64::from(p.width) / 2.0 - 0.3;
                    let last = panels.iter().map(edge).fold(0.0, f64::max);
                    (first + last * side).clamp(0.0, length)
                },
                |i| posts[i],
            )
        };
        let (from, to) = (end(0.0, -1.0), end(length, 1.0));
        let ground = |at: f64| env.grader.surface(a + along * at);
        let foot = a + along * first;
        let z = ground(first);
        let bridge = SignBridge {
            from: (from - first) as f32,
            to: (to - first) as f32,
            height: (ground(length / 2.0) + self.height - z) as f32,
            posts: posts
                .iter()
                .map(|at| [(at - first) as f32, (ground(*at) - z) as f32])
                .collect(),
            truss: self.truss,
            panels,
        };
        let kind = PropKind::SignBridge(Box::new(bridge));
        (foot, z, -geom::left(along), kind)
    }
}

/// Meters between `p` and the closest lane for traffic.
fn lane_room(env: &Env, p: DVec2) -> f64 {
    let near = env.streets.locate(geom::around(p, 16.0));
    near.flat_map(|s| {
        let e = &env.input.roads.edges[s.id as usize].attr;
        let (d, t) = geom::seg_dist(p, s.a, s.b);
        let right = d * -geom::left(s.b - s.a).dot(p - s.a).signum();
        let beside = t > 0.0 && t < 1.0;
        let lanes = e.lanes.iter().enumerate();
        lanes
            .filter(move |(_, l)| {
                beside && !matches!(l.kind, LaneKind::Shoulder | LaneKind::Median)
            })
            .map(move |(i, l)| {
                (right - f64::from(e.lane_offset(i))).abs() - f64::from(l.width) / 2.0
            })
    })
    .fold(f64::INFINITY, f64::min)
}

impl Sign {
    fn panel(self, first: f32) -> BridgePanel {
        let (usual, face) = match self.face {
            Face::Guide {
                color,
                rows,
                arrow,
                strip,
                tab,
            } => (
                5.0,
                PanelFace::Guide {
                    color,
                    rows,
                    arrow,
                    strip,
                    tab,
                },
            ),
            Face::Split { columns } => (
                columns.iter().map(|c| c.width).sum(),
                PanelFace::Split { columns },
            ),
            Face::Toll { prices } => (7.7, PanelFace::Toll { prices }),
            Face::Board => (8.0, PanelFace::Board),
            Face::Catwalk => (8.0, PanelFace::Catwalk),
            Face::Lane { hung: true } => (1.1, PanelFace::Lane { hung: true }),
            Face::Lane { hung } => (1.4, PanelFace::Lane { hung }),
            Face::Shoulder { hung } => (2.4, PanelFace::Shoulder { hung }),
            Face::Camera => (0.2, PanelFace::Camera),
            Face::Reader => (3.0, PanelFace::Reader),
        };
        BridgePanel {
            at: self.at - first,
            width: self.width.unwrap_or(usual),
            back: self.faces == Bound::Westbound,
            face,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_hang_on_their_beams() {
        for bridge in load().unwrap() {
            let [a, b] = bridge.ends();
            let on = -0.5..=a.distance(b) + 0.5;
            assert!(!bridge.posts.is_empty());
            assert!(bridge.posts.iter().all(|at| on.contains(at)));
            assert!(bridge.signs.iter().all(|s| on.contains(&s.at.into())));
        }
    }
}
