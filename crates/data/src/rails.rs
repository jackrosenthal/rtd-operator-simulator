//! Builds the rail graph from OpenStreetMap ways.

use std::collections::HashMap;

use glam::DVec2;
use rtd_core::geo::TileId;
use rtd_core::world::*;
use serde::{Deserialize, Serialize};

use crate::osm::Osm;
use crate::roads::{Mask, level, speed_limit};

#[derive(Serialize, Deserialize)]
pub struct Rail {
    pub attr: RailEdge,
    pub layer: i8,
    pub pts: Vec<DVec2>,
    pub z: Vec<f64>,
    /// Preferred running along `pts` (1), against (-1), or either (0).
    pub direction: i8,
    pub service: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Node {
    pub osm: u32,
    pub p: DVec2,
    pub z: f64,
    pub edges: Vec<u32>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Rails {
    pub nodes: Vec<Node>,
    pub edges: Vec<Rail>,
}

pub fn build(osm: &Osm, mask: &Mask, road_nodes: &HashMap<u32, u32>) -> Rails {
    let ways: Vec<_> = osm
        .ways
        .iter()
        .filter(|w| matches!(w.tags.get("railway"), Some("rail" | "light_rail" | "tram")))
        .filter(|w| {
            w.nodes
                .iter()
                .any(|&n| mask.contains(&TileId::containing(osm.pos[n as usize])))
        })
        .collect();
    let mut uses: HashMap<u32, u8> = HashMap::new();
    for w in &ways {
        for &n in &w.nodes {
            *uses.entry(n).or_default() += 1;
        }
    }
    let mut out = Rails::default();
    let mut ix: HashMap<u32, u32> = HashMap::new();
    for w in ways {
        let t = &w.tags;
        let rtd = |k| {
            t.get(k).is_some_and(|v| {
                [
                    "RTD",
                    "Denver Transit Partners",
                    "Regional Transportation District",
                ]
                .iter()
                .any(|o| v.contains(o))
            })
        };
        let electrified = matches!(t.get("electrified"), Some("contact_line" | "yes"))
            || t.has("voltage")
            || rtd("name")
            || rtd("operator");
        let kind = match t.get("railway") {
            Some("rail") if electrified => RailKind::CommuterRail,
            Some("rail") => RailKind::Freight,
            _ => RailKind::LightRail,
        };
        let lv = level(t);
        let mut start = 0;
        for i in 1..w.nodes.len() {
            let n = w.nodes[i];
            if i + 1 != w.nodes.len() && uses[&n] < 2 && !road_nodes.contains_key(&n) {
                continue;
            }
            let mut run = w.nodes[start..=i].to_vec();
            start = i;
            run.dedup();
            if run.len() < 2 {
                continue;
            }
            let mut node = |n: u32| {
                *ix.entry(n).or_insert_with(|| {
                    out.nodes.push(Node {
                        osm: n,
                        p: osm.pos[n as usize],
                        z: 0.0,
                        edges: vec![],
                    });
                    out.nodes.len() as u32 - 1
                })
            };
            let (from, to) = (node(run[0]), node(run[run.len() - 1]));
            let e = out.edges.len() as u32;
            out.nodes[from as usize].edges.push(e);
            if from != to {
                out.nodes[to as usize].edges.push(e);
            }
            out.edges.push(Rail {
                attr: RailEdge {
                    from: RailNodeIx(from),
                    to: RailNodeIx(to),
                    points: vec![],
                    kind,
                    electrified: electrified || kind == RailKind::LightRail,
                    in_street: false,
                    bridge: lv.bridge,
                    tunnel: lv.tunnel,
                    yard: t.is("service", "yard"),
                    speed_limit: t
                        .has("maxspeed")
                        .then(|| speed_limit(t, RoadClass::Motorway, false)),
                },
                layer: lv.layer,
                pts: run.iter().map(|&n| osm.pos[n as usize]).collect(),
                z: vec![],
                direction: match t.get("railway:preferred_direction") {
                    Some("forward") => 1,
                    Some("backward") => -1,
                    _ => 0,
                },
                service: t.has("service"),
            });
        }
    }
    out
}
