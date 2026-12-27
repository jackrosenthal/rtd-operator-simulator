//! Stops of Boulder's HOP, which RTD's feed leaves out or lists without trips.
//! The game adds the trips.

use std::collections::HashSet;

use anyhow::Result;
use glam::DVec2;
use rtd_core::network::{Stop, StopIx};
use rtd_core::{assets, geo};
use serde::Deserialize;

use crate::geom;
use crate::gtfs::Feed;
use crate::roads::{Roads, RoadsExt};

#[derive(Deserialize)]
pub struct Table {
    pub line: Vec<Line>,
}

#[derive(Deserialize)]
pub struct Line {
    pub sign: String,
    pub stops: Vec<Call>,
}

#[derive(Deserialize)]
pub struct Call {
    pub name: String,
    stop: String,
    at: [f64; 2],
}

impl Table {
    pub fn load() -> Result<Self> {
        assets::load("service/hop.toml")
    }
}

/// Adds the stops which no trip in the feed serves, and returns them.
pub fn add_stops(feed: &mut Feed) -> Result<Vec<StopIx>> {
    let net = &mut feed.network;
    let calls = net.patterns.iter().flat_map(|p| &p.stops);
    let mut done: HashSet<String> = calls.map(|s| net.stops[s.stop.ix()].id.clone()).collect();
    let gates = net.stops.iter().filter(|s| s.gate.is_some());
    done.extend(gates.map(|s| s.id.clone()));
    let mut out = Vec::new();
    for call in Table::load()?.line.into_iter().flat_map(|l| l.stops) {
        if !done.insert(call.stop.clone()) {
            continue;
        }
        let at = geo::project(call.at[0], call.at[1]);
        let i = net.stops.iter().position(|s| s.id == call.stop);
        let i = i.unwrap_or_else(|| {
            net.stops.push(Stop {
                id: call.stop,
                name: String::new(),
                desc: String::new(),
                pos: [0.0; 3],
                gate: None,
                parent: None,
                is_station: false,
                wheelchair: true,
            });
            feed.stop_pos.push(at);
            net.stops.len() - 1
        });
        net.stops[i].name = call.name;
        feed.stop_pos[i] = at;
        out.push(StopIx(i as u32));
    }
    Ok(out)
}

/// The post of a sign beside the nearest street: place, height of the street,
/// and heading of the traffic at the curb.
pub fn beside_street(roads: &Roads, at: DVec2) -> Option<(DVec2, f64, DVec2)> {
    const REACH: f64 = 20.0;
    /// From the curb to the post.
    const SETBACK: f64 = 0.6;
    let streets = roads.edges.iter().filter(|e| e.attr.class.street());
    let sides = streets.flat_map(|e| {
        let half = f64::from(e.attr.width()) / 2.0;
        e.pts.windows(2).enumerate().map(move |(i, w)| {
            let (d, t) = geom::seg_dist(at, w[0], w[1]);
            (d - half, half, e, i, t)
        })
    });
    let (gap, half, e, i, t) = sides.min_by(|a, b| a.0.total_cmp(&b.0))?;
    if gap > REACH {
        return None;
    }
    let along = (e.pts[i + 1] - e.pts[i]).normalize_or_zero();
    let foot = e.pts[i].lerp(e.pts[i + 1], t);
    // Riders wait at the right of the bus.
    let dir = if geom::left(along).dot(at - foot) > 0.0 {
        -along
    } else {
        along
    };
    let off = (gap + half).max(half + SETBACK);
    let z = e.z[i] + (e.z[i + 1] - e.z[i]) * t;
    Some((foot - geom::left(dir) * off, z, dir))
}
