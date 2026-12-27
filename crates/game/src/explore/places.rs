//! Places to start from: a short list, and every stop and station.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use glam::{DVec2, DVec3};
use rtd_core::geo::project;
use rtd_core::network::{Network, StopIx};
use rtd_world::World;
use rustc_hash::FxHashMap;
use serde::Deserialize;

use super::drone::{Drone, Wish};
use super::limits;
use crate::weather::Choice;

/// Stops with one name this close together count as one place.
const SAME: f64 = 400.0;
/// Results of a search.
const RESULTS: usize = 80;

/// Latitude, longitude, and meters above the ground.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    at: [f64; 2],
    height: f64,
}

impl Spot {
    fn point(self) -> DVec3 {
        project(self.at[0], self.at[1]).extend(self.height)
    }
}

/// An entry of `assets/menu/places.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Also names the picture, `assets/menu/places/<id>.jpg`.
    pub id: String,
    pub name: String,
    /// Where the drone starts, and what the camera looks at.
    pub from: Spot,
    pub look: Spot,
    /// When the picture shows the place.  See [`crate::show::shots::moment`].
    pub time: String,
    /// Month and day; today by default.
    pub date: Option<[i8; 2]>,
    #[serde(default)]
    pub weather: Choice,
    /// Flies the drone in a film.
    #[serde(default)]
    pub script: Vec<Leg>,
}

/// The sticks for some seconds of a film.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Leg {
    pub seconds: f64,
    go: [f64; 3],
    turn: [f64; 2],
    fast: bool,
    slow: bool,
    /// See [`super::Explore::pace`].
    pub pace: usize,
}

impl Leg {
    pub fn wish(&self) -> Wish {
        Wish {
            go: self.go.into(),
            turn: self.turn.into(),
            fast: self.fast.into(),
            slow: self.slow.into(),
            ..Wish::default()
        }
    }
}

#[derive(Deserialize)]
struct File {
    place: Vec<Entry>,
}

/// Reads the built-in list, or the file at `path`.
pub fn list(path: Option<&Path>) -> Result<Vec<Entry>> {
    let file: File = match path {
        Some(path) => toml::from_str(&std::fs::read_to_string(path)?)?,
        None => rtd_core::assets::load("menu/places.toml")?,
    };
    Ok(file.place)
}

/// Where a flight starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// East, north, and meters above the ground.
    pub from: DVec3,
    pub look: DVec3,
}

impl From<&Entry> for Place {
    fn from(e: &Entry) -> Self {
        Self {
            name: e.name.clone(),
            from: e.from.point(),
            look: e.look.point(),
        }
    }
}

impl Place {
    /// The drone at the start, above any roof there.
    pub fn drone(&self, world: &World) -> Drone {
        let stand = |p: DVec3| {
            let p2 = p.truncate();
            let land = world.horizon_height(p2).unwrap_or(0.0);
            let ground = limits::ground(world, p2.extend(land + 30.0));
            p2.extend(ground + p.z)
        };
        let (mut from, look) = (stand(self.from), stand(self.look));
        if let Some(roof) = limits::roof(world, from.truncate()) {
            from.z = from.z.max(roof + 12.0);
        }
        let way = look - from;
        let yaw = way.y.atan2(way.x);
        let pitch = way.z.atan2(way.truncate().length());
        Drone::new(from, yaw, pitch)
    }
}

/// A stop, a station, or the stops of a corner.
#[derive(Clone, Debug)]
pub struct Corner {
    pub name: String,
    /// Names of the routes which stop there.
    pub routes: Vec<String>,
    pub station: bool,
    pub at: DVec2,
    /// Stations, and stops outside of stations.
    pub stops: Vec<StopIx>,
    /// For the search.
    words: String,
}

impl Corner {
    /// Without stops.
    pub fn named(name: &str, at: DVec2) -> Self {
        Self {
            name: name.to_owned(),
            routes: Vec::new(),
            station: false,
            at,
            stops: Vec::new(),
            words: plain(name),
        }
    }

    /// A view of the stop from the south.
    pub fn place(&self) -> Place {
        Place {
            name: self.name.clone(),
            from: (self.at - DVec2::Y * 75.0).extend(45.0),
            look: self.at.extend(2.0),
        }
    }
}

/// Every corner with service, in the order of the names.
pub fn corners(net: &Network) -> Vec<Corner> {
    let home = |s: StopIx| net.stops[s.ix()].parent.unwrap_or(s);
    let mut routes: FxHashMap<StopIx, BTreeSet<usize>> = FxHashMap::default();
    for p in &net.patterns {
        for s in &p.stops {
            routes.entry(home(s.stop)).or_default().insert(p.route.ix());
        }
    }
    let titles = titles(net);
    let title = |s: StopIx| titles.get(&s).unwrap_or(&net.stops[s.ix()].name);
    let mut stops: Vec<_> = routes.into_iter().collect();
    stops.sort_by(|a, b| (title(a.0), a.0.ix()).cmp(&(title(b.0), b.0.ix())));
    let mut out: Vec<(Corner, BTreeSet<usize>)> = Vec::new();
    for (ix, routes) in stops {
        let (stop, name) = (&net.stops[ix.ix()], title(ix));
        let at = DVec2::new(stop.pos[0].into(), stop.pos[1].into());
        let mut twins = out.iter_mut().rev().take_while(|c| c.0.name == *name);
        if let Some(twin) = twins.find(|c| c.0.at.distance(at) < SAME) {
            twin.1.extend(routes);
            twin.0.stops.push(ix);
            continue;
        }
        let corner = Corner {
            station: stop.is_station,
            stops: vec![ix],
            ..Corner::named(name, at)
        };
        out.push((corner, routes));
    }
    let name = |r: usize| net.routes[r].short_name.clone();
    out.into_iter()
        .map(|(c, routes)| Corner {
            routes: routes.into_iter().map(name).collect(),
            ..c
        })
        .collect()
}

/// Names of the stations as the signs at most gates have them, e.g., `US 36 &
/// Table Mesa Station` for `Table Mesa`.
fn titles(net: &Network) -> FxHashMap<StopIx, String> {
    let mut votes: FxHashMap<StopIx, BTreeMap<&str, usize>> = FxHashMap::default();
    for s in &net.stops {
        let Some(p) = s.parent else { continue };
        let ends = [" Gate ", " Track "].iter().filter_map(|e| s.name.find(e));
        let name = &s.name[..ends.min().unwrap_or(s.name.len())];
        *votes.entry(p).or_default().entry(name).or_default() += 1;
    }
    let most = |names: BTreeMap<&str, usize>| {
        let best = names.into_iter().max_by_key(|n| n.1);
        best.map_or_else(String::new, |n| n.0.to_owned())
    };
    votes.into_iter().map(|(p, n)| (p, most(n))).collect()
}

/// Lower case, with single spaces between words, and without `&` and `and`.
fn plain(text: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let kept: Vec<&str> = words.filter(|w| !w.is_empty() && *w != "and").collect();
    kept.join(" ")
}

/// Positions of the corners which have every word of `text`, the best first:
/// names which begin with the text, and then stations and busy corners.
pub fn search(corners: &[Corner], text: &str) -> Vec<usize> {
    let text = plain(text);
    if text.is_empty() {
        return Vec::new();
    }
    let has = |c: &Corner, word: &str| c.words.split(' ').any(|w| w.starts_with(word));
    let mut found: Vec<usize> = (0..corners.len())
        .filter(|&i| text.split(' ').all(|w| has(&corners[i], w)))
        .collect();
    found.sort_by_key(|&i| {
        let c = &corners[i];
        let begins = c.words.starts_with(&text);
        (!begins, !c.station, std::cmp::Reverse(c.routes.len()))
    });
    found.truncate(RESULTS);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(name: &str, station: bool) -> Corner {
        Corner {
            routes: vec!["0".into()],
            station,
            ..Corner::named(name, DVec2::ZERO)
        }
    }

    #[test]
    fn finds_corners_whatever_the_order_of_the_streets() {
        let all = [
            corner("Broadway & W Colfax Ave", false),
            corner("Colfax & Broadway Station", true),
            corner("Broadway & 1st Ave", false),
        ];
        assert_eq!(search(&all, "colfax and broad"), [1, 0]);
        assert_eq!(search(&all, "Broadway"), [0, 2, 1]);
        assert!(search(&all, "  ").is_empty());
    }
}
