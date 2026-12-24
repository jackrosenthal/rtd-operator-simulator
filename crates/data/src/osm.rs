//! Extracts the useful part of an OpenStreetMap PBF, projected to world
//! coordinates.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use osmpbf::{Element, ElementReader, RelMemberType};
use rayon::prelude::*;
use rtd_core::geo;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tags(pub Vec<(Box<str>, Box<str>)>);

impl Tags {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(a, _)| &**a == k).map(|(_, v)| &**v)
    }
    pub fn set(&mut self, k: &str, v: &str) {
        self.0.retain(|(a, _)| &**a != k);
        self.0.push((k.into(), v.into()));
    }
    pub fn is(&self, k: &str, v: &str) -> bool {
        self.get(k) == Some(v)
    }
    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    pub fn num(&self, k: &str) -> Option<f64> {
        let v = self.get(k)?.trim();
        let v = v.strip_suffix('m').unwrap_or(v).trim();
        if let Some(ft) = v.strip_suffix("ft").or_else(|| v.strip_suffix('\'')) {
            return ft.trim().parse::<f64>().ok().map(|f| f * 0.3048);
        }
        v.parse().ok()
    }
    fn collect<'a>(it: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        const NOISE: [&str; 8] = [
            "tiger:",
            "source",
            "note",
            "gnis:",
            "created_by",
            "addr:",
            "ele",
            "fixme",
        ];
        Self(
            it.filter(|(k, _)| !NOISE.iter().any(|n| k.starts_with(n)))
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Way {
    pub id: i64,
    /// Indices into `Osm::pos`.
    pub nodes: Vec<u32>,
    pub tags: Tags,
}

impl Way {
    pub fn closed(&self) -> bool {
        self.nodes.len() > 3 && self.nodes.first() == self.nodes.last()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Relation {
    pub id: i64,
    /// Way index and role.
    pub ways: Vec<(u32, Box<str>)>,
    pub tags: Tags,
}

/// A turn which signs forbid, or, for `only`, the one turn which signs allow.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Restriction {
    pub from: i64,
    /// Index into `Osm::pos`, or into `Roads::nodes`.
    pub via: u32,
    pub to: i64,
    pub only: bool,
    pub buses_exempt: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Osm {
    pub pos: Vec<DVec2>,
    pub node_tags: HashMap<u32, Tags>,
    pub ways: Vec<Way>,
    pub relations: Vec<Relation>,
    /// Restrictions at a single node, at all hours.
    pub restrictions: Vec<Restriction>,
}

/// `(min, max)` in world meters.
pub type Bounds = (DVec2, DVec2);

const WAY_KEYS: [&str; 19] = [
    "highway",
    "railway",
    "building",
    "building:part",
    "destroyed:building",
    "landuse",
    "natural",
    "leisure",
    "water",
    "waterway",
    "barrier",
    "amenity",
    "aeroway",
    "man_made",
    "public_transport",
    "area:highway",
    "power",
    "place",
    "golf",
];

fn merge<T>(mut a: Vec<T>, mut b: Vec<T>) -> Vec<T> {
    if a.len() < b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    a.append(&mut b);
    a
}

/// Reads a turn restriction, with the ID of the node where it applies.
fn restriction(r: &osmpbf::Relation) -> Option<(i64, Restriction)> {
    let tag = |key: &str| r.tags().find(|(k, _)| *k == key).map(|(_, v)| v);
    let kind = tag("restriction").filter(|_| tag("type") == Some("restriction"))?;
    let only = kind.starts_with("only_");
    if !only && !kind.starts_with("no_") || kind == "no_right_turn_on_red" {
        return None;
    }
    let member = |role: &str, kind: RelMemberType| {
        let mut all = r.members().filter(|m| m.role().is_ok_and(|x| x == role));
        let first = all.next().filter(|m| m.member_type == kind)?;
        all.next().is_none().then_some(first.member_id)
    };
    let via = member("via", RelMemberType::Node)?;
    let r = Restriction {
        from: member("from", RelMemberType::Way)?,
        via: 0,
        to: member("to", RelMemberType::Way)?,
        only,
        buses_exempt: tag("except")
            .is_some_and(|v| v.split(';').any(|v| matches!(v.trim(), "psv" | "bus"))),
    };
    Some((via, r))
}

impl Osm {
    pub fn extract(path: &Path, bounds: Bounds) -> Result<Self> {
        type RawRel = (i64, Vec<(i64, Box<str>)>, Tags);
        type Raw = (
            Vec<(i64, DVec2)>,
            Vec<(i64, Tags)>,
            Vec<(i64, Vec<i64>, Tags)>,
            Vec<RawRel>,
            Vec<(i64, Restriction)>,
        );
        let node = |out: &mut Raw, id: i64, lat: f64, lon: f64, tags: &mut dyn FnMut() -> Tags| {
            let p = geo::project(lat, lon);
            if p.cmpge(bounds.0).all() && p.cmple(bounds.1).all() {
                out.0.push((id, p));
                let t = tags();
                if !t.0.is_empty() {
                    out.1.push((id, t));
                }
            }
        };
        let (mut nodes, tagged, ways, rels, mut turns) = ElementReader::from_path(path)?
            .par_map_reduce(
                |e| {
                    let mut out = Raw::default();
                    match e {
                        Element::Node(n) => node(&mut out, n.id(), n.lat(), n.lon(), &mut || {
                            Tags::collect(n.tags())
                        }),
                        Element::DenseNode(n) => {
                            node(&mut out, n.id(), n.lat(), n.lon(), &mut || {
                                Tags::collect(n.tags())
                            })
                        }
                        Element::Way(w) => {
                            if w.tags().any(|(k, _)| WAY_KEYS.contains(&k)) || w.tags().len() == 0 {
                                out.2
                                    .push((w.id(), w.refs().collect(), Tags::collect(w.tags())));
                            }
                        }
                        Element::Relation(r) => {
                            if r.tags().any(|(k, v)| k == "type" && v == "multipolygon") {
                                let m = r
                                    .members()
                                    .filter(|m| m.member_type == RelMemberType::Way)
                                    .map(|m| (m.member_id, m.role().unwrap_or("").into()))
                                    .collect();
                                out.3.push((r.id(), m, Tags::collect(r.tags())));
                            }
                            out.4.extend(restriction(&r));
                        }
                    }
                    out
                },
                Raw::default,
                |a, b| {
                    (
                        merge(a.0, b.0),
                        merge(a.1, b.1),
                        merge(a.2, b.2),
                        merge(a.3, b.3),
                        merge(a.4, b.4),
                    )
                },
            )?;
        nodes.par_sort_unstable_by_key(|n| n.0);
        let find = |id: i64| nodes.binary_search_by_key(&id, |n| n.0).ok();

        // Ways clipped to runs of nodes inside the bounds.
        let mut clipped: Vec<(i64, Vec<usize>, Tags)> = ways
            .into_par_iter()
            .flat_map_iter(|(id, refs, tags)| {
                let mut runs: Vec<Vec<usize>> = vec![vec![]];
                for r in refs {
                    match find(r) {
                        Some(i) => runs.last_mut().unwrap().push(i),
                        None => runs.push(vec![]),
                    }
                }
                runs.into_iter()
                    .filter(|r| r.len() > 1)
                    .map(move |r| (id, r, tags.clone()))
            })
            .collect();
        clipped.par_sort_by_key(|w| w.0);

        let mut used = vec![u32::MAX; nodes.len()];
        for (_, r, _) in &clipped {
            for &i in r {
                used[i] = 0;
            }
        }
        let tagged: Vec<(usize, Tags)> = tagged
            .into_iter()
            .filter_map(|(id, t)| Some((find(id)?, t)))
            .collect();
        for (i, _) in &tagged {
            used[*i] = 0;
        }
        let mut pos = Vec::new();
        for (i, u) in used.iter_mut().enumerate() {
            if *u == 0 {
                *u = pos.len() as u32;
                pos.push(nodes[i].1);
            }
        }
        let ways: Vec<Way> = clipped
            .into_iter()
            .map(|(id, r, tags)| Way {
                id,
                nodes: r.into_iter().map(|i| used[i]).collect(),
                tags,
            })
            .collect();
        let relations = rels
            .into_iter()
            .filter_map(|(id, m, tags)| {
                let ways: Vec<_> = m
                    .into_iter()
                    .filter_map(|(w, role)| {
                        let i = ways.binary_search_by_key(&w, |w| w.id).ok()?;
                        Some((i as u32, role))
                    })
                    .collect();
                (!ways.is_empty()).then_some(Relation { id, ways, tags })
            })
            .collect();
        turns.sort_by_key(|t| (t.0, t.1.from, t.1.to));
        let restrictions = turns
            .into_iter()
            .filter_map(|(via, r)| {
                let via = used[find(via)?];
                (via != u32::MAX).then_some(Restriction { via, ..r })
            })
            .collect();
        Ok(Self {
            pos,
            node_tags: tagged.into_iter().map(|(i, t)| (used[i], t)).collect(),
            ways,
            relations,
            restrictions,
        })
    }

    pub fn points(&self, w: &Way) -> Vec<DVec2> {
        w.nodes.iter().map(|&n| self.pos[n as usize]).collect()
    }

    /// Joins a multipolygon's ways into closed rings: outer, then inner.
    pub fn rings(&self, r: &Relation) -> (Vec<Vec<DVec2>>, Vec<Vec<DVec2>>) {
        let assemble = |inner: bool| {
            let mut parts: Vec<Vec<u32>> = r
                .ways
                .iter()
                .filter(|(_, role)| (&**role == "inner") == inner)
                .map(|(w, _)| self.ways[*w as usize].nodes.clone())
                .collect();
            let mut rings = Vec::new();
            while let Some(mut cur) = parts.pop() {
                while cur.first() != cur.last() {
                    let end = *cur.last().unwrap();
                    let Some(i) = parts
                        .iter()
                        .position(|p| p.first() == Some(&end) || p.last() == Some(&end))
                    else {
                        break;
                    };
                    let mut p = parts.swap_remove(i);
                    if p.first() != Some(&end) {
                        p.reverse();
                    }
                    cur.extend_from_slice(&p[1..]);
                }
                if cur.first() == cur.last() && cur.len() > 3 {
                    cur.pop();
                    rings.push(cur.iter().map(|&n| self.pos[n as usize]).collect());
                }
            }
            rings
        };
        (assemble(false), assemble(true))
    }
}
