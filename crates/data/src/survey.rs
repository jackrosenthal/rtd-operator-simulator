//! Reads the lanes of streets that buses use from aerial photos.

use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use glam::DVec2;
use rtd_core::geo;
use rtd_core::world::*;
use tracing::{info, warn};

use crate::curbs::{self, Curbs, Section, Survey, Way, cells, describe};
use crate::geom;
use crate::imagery::stripes::{Profile, Stripe};
use crate::imagery::{Source, local_shift};
use crate::layout::{self, Street};
use crate::{busways, lanes, pavement};

/// Longest and shortest stretch to read at once, in meters.
const LONGEST: f64 = 220.0;
const SHORTEST: f64 = 16.0;

/// Edges which carry the same lanes on, head to tail.
fn chains(s: &Survey, take: &[bool]) -> Vec<Vec<usize>> {
    let g = &s.graph;
    let same = |a: &RoadEdge, b: &RoadEdge| {
        a.name == b.name
            && a.class == b.class
            && a.layer == b.layer
            && describe(&a.lanes) == describe(&b.lanes)
    };
    let next = |i: usize| -> Option<usize> {
        let e = &g.edges[i];
        let node = &g.nodes[e.to.ix()];
        if matches!(node.control, Control::Signal | Control::AllWayStop) && node.junction.is_some()
        {
            return None;
        }
        let mut found = node
            .edges
            .iter()
            .map(|x| x.ix())
            .filter(|&j| j != i && take[j] && g.edges[j].from == e.to && same(e, &g.edges[j]));
        let j = found.next()?;
        found.next().is_none().then_some(j)
    };
    let mut before = vec![false; take.len()];
    let follow: Vec<Option<usize>> = (0..take.len())
        .map(|i| if take[i] { next(i) } else { None })
        .collect();
    for j in follow.iter().flatten() {
        before[*j] = true;
    }
    let mut done = vec![false; take.len()];
    let mut out = Vec::new();
    let starts = (0..take.len()).filter(|&i| take[i] && !before[i]);
    // Rings have no start, so begin anywhere.
    let rest = (0..take.len()).filter(|&i| take[i]);
    for start in starts.chain(rest) {
        let mut chain = Vec::new();
        let mut len = 0.0;
        let mut at = Some(start);
        while let Some(i) = at.filter(|&i| !done[i]) {
            done[i] = true;
            let l = geom::length(&s.lines[i]);
            if len + l > LONGEST && !chain.is_empty() {
                out.push(std::mem::take(&mut chain));
                len = 0.0;
            }
            chain.push(i);
            len += l;
            at = follow[i];
        }
        if !chain.is_empty() {
            out.push(chain);
        }
    }
    out
}

/// Edge, and the meters along the edge.
type Place = (usize, f64);

/// A stretch with the same curbs from end to end.
struct Piece {
    /// Edge, with the meters along the edge and the section there.
    parts: Vec<(usize, f64, Section)>,
}

fn median(v: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = v.collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Splits a chain where the pavement widens or narrows to stay.
fn pieces(all: Vec<(usize, f64, Section)>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut now: Vec<(usize, f64, Section)> = Vec::new();
    for (k, x) in all.iter().enumerate() {
        let far = |s: &Section| {
            let m = median(now.iter().rev().take(12).map(|x| x.2.width()));
            (s.width() - m).abs() > 0.8
        };
        let moved = now.len() >= 3 && all[k..].iter().take(3).all(|x| far(&x.2));
        if moved {
            out.push(Piece {
                parts: std::mem::take(&mut now),
            });
        }
        now.push(*x);
    }
    out.push(Piece { parts: now });
    out
}

struct Row {
    trips: u32,
    /// How much better the paint fits these lanes than the map's.
    gain: f64,
    street: String,
    ends: [DVec2; 2],
    seen: Vec<Lane>,
    captured: String,
    stripes: String,
    /// More to say about the stretch, for people.
    notes: String,
}

struct Reader<'a> {
    data: &'a Path,
    source: Source,
    survey: &'a Survey,
    ways: Vec<Way<'a>>,
    index: geom::SegIndex,
    curbs: Curbs,
}

impl Reader<'_> {
    fn read(&self, chain: &[usize]) -> Result<Vec<Row>> {
        let mut all = Vec::new();
        for &i in chain {
            let found = curbs::sections(&self.curbs, &self.ways, &self.index, i);
            all.extend(found.into_iter().map(|(s, x)| (i, s, x)));
        }
        let Some(last) = chain.last() else {
            return Ok(vec![]);
        };
        // Short pieces join the one before.
        let mut kept: Vec<(Piece, Place)> = Vec::new();
        for p in pieces(all) {
            let Some(x) = p.parts.first() else { continue };
            let start = if kept.is_empty() {
                (chain[0], 0.0)
            } else {
                (x.0, x.1)
            };
            if self.long(&p) >= SHORTEST {
                kept.push((p, start));
            }
        }
        let end = (*last, geom::length(&self.survey.lines[*last]));
        let ends: Vec<Place> = kept.iter().skip(1).map(|x| x.1).chain([end]).collect();
        let mut out = Vec::new();
        for ((p, start), end) in kept.iter().zip(ends) {
            out.extend(self.piece(p, *start, end)?);
        }
        Ok(out)
    }

    /// Meters that a piece covers.
    fn long(&self, p: &Piece) -> f64 {
        p.parts
            .chunk_by(|a, b| a.0 == b.0)
            .map(|r| r[r.len() - 1].1 - r[0].1)
            .sum()
    }

    fn point(&self, (e, s): Place) -> DVec2 {
        let line = &self.survey.lines[e];
        geom::point_at(line, &geom::cumulative(line), s).0
    }

    fn piece(&self, p: &Piece, start: Place, end: Place) -> Result<Option<Row>> {
        let s = self.survey;
        // Runs along each edge.
        let runs: Vec<&[(usize, f64, Section)]> = p.parts.chunk_by(|a, b| a.0 == b.0).collect();
        let long = self.long(p);
        let width = median(p.parts.iter().map(|x| x.2.width()));
        let first = &p.parts[0];
        // Inset, so that the ends lie on this road and not on the next.
        let inset = |e: usize| (geom::length(&s.lines[e]) / 3.0).min(5.0);
        let (a, b) = (
            self.point((start.0, start.1 + inset(start.0))),
            self.point((end.0, end.1 - inset(end.0))),
        );
        let mut profile = Profile::new(-width / 2.0 - 1.0, width / 2.0 + 1.0);
        let shift = local_shift(self.source, self.data, (a + b) / 2.0)?;
        let mut date = String::new();
        for r in &runs {
            let line = &s.lines[r[0].0];
            let (from, to) = (r[0].1, r[r.len() - 1].1);
            if to - from < 2.0 {
                continue;
            }
            let at: Vec<f64> = r.iter().map(|x| x.1).collect();
            // Smooth out bus bulbs and bad traces.
            let middle: Vec<f64> = (0..r.len())
                .map(|k| {
                    let near = &r[k.saturating_sub(3)..(k + 4).min(r.len())];
                    median(near.iter().map(|x| (x.2.left + x.2.right) / 2.0))
                })
                .collect();
            let cum = geom::cumulative(line);
            let ends = [from, to].map(|s| geom::point_at(line, &cum, s).0);
            let inner = line
                .iter()
                .zip(&cum)
                .filter(|(_, c)| **c > from && **c < to)
                .map(|(p, _)| *p);
            let (lo, hi) = geom::bounds(inner.chain(ends));
            let margin = width / 2.0 + 6.0;
            let photo =
                self.source
                    .read(self.data, &[lo - margin + shift, hi + margin + shift], 0.05)?;
            date.clone_from(&photo.date);
            let drift = |s: f64| match at.len() {
                1 => middle[0],
                _ => geom::lerp_at(&at, &middle, s),
            };
            profile.add(&photo, shift, line, (from, to), drift);
        }
        // From the left curb.
        let stripes: Vec<Stripe> = profile
            .stripes()
            .iter()
            .rev()
            .map(|x| Stripe {
                at: width / 2.0 - x.at,
                ..*x
            })
            .collect();
        let e = &s.graph.edges[first.0];
        let shared = p.parts.iter().filter(|x| x.2.shared).count() * 2 > p.parts.len();
        let mut street = Street::of(e);
        street.shared = shared;
        let Some((best, kept)) = layout::choose(&e.lanes, width, street, Some(&stripes)) else {
            return Ok(None);
        };
        let trips = p
            .parts
            .iter()
            .map(|x| s.traffic[x.0].values().sum::<u32>())
            .max();
        let seen: Vec<String> = stripes
            .iter()
            .map(|x| {
                let hue = if x.yellow { "y" } else { "w" };
                format!("{:.1}{hue}{:.0}", x.at, x.duty * 100.0)
            })
            .collect();
        let mut lanes = best.lanes;
        // A lane added on the way into a signal is a turn pocket.
        let signal = |n: NodeIx| s.graph.nodes[n.ix()].control == Control::Signal;
        for (forward, to) in [(true, end.0), (false, start.0)] {
            let edge = &s.graph.edges[to];
            let node = if forward { edge.to } else { edge.from };
            let count = |v: &[Lane]| {
                let mine = |l: &&Lane| l.forward == forward && l.kind == LaneKind::Drive;
                v.iter().filter(mine).count()
            };
            let one_way = lanes.iter().all(|l| l.forward);
            if !one_way && long < 130.0 && signal(node) && count(&lanes) > count(&e.lanes) {
                let mine = |l: &&mut Lane| l.forward == forward && l.kind == LaneKind::Drive;
                let inner = if forward {
                    lanes.iter_mut().find(mine)
                } else {
                    lanes.iter_mut().rev().find(mine)
                };
                if let Some(l) = inner {
                    l.turns = TURN_LEFT;
                }
            }
        }
        Ok(Some(Row {
            trips: trips.unwrap_or(0),
            gain: kept.map_or(99.0, |k| k.cost - best.cost),
            street: e
                .name
                .map_or(String::new(), |n| s.graph.names[n as usize].clone()),
            ends: [a, b],
            seen: lanes,
            captured: date,
            stripes: seen.join(" "),
            notes: format!(
                "{long:.0}\t{}\t{:?}\t{width:.1}\t{}\t{}\t{:.1}",
                trips.unwrap_or(0),
                e.class,
                u8::from(shared),
                describe(&e.lanes),
                best.cost,
            ),
        }))
    }
}

fn degrees(p: DVec2) -> [f64; 2] {
    geo::unproject(p).into()
}

/// Writes a table of the lanes seen on every street with at least `trips` bus
/// trips on a weekday, or on the streets in `only`.  With a `gain`, keeps only
/// the rows which beat the map by that much, as `assets/network` wants them.
pub fn run(
    data: &Path,
    source: Source,
    trips: u32,
    only: &[String],
    gain: Option<f64>,
    out: &Path,
) -> Result<()> {
    let survey = Survey::load(data)?;
    let g = &survey.graph;
    let take: Vec<bool> = g
        .edges
        .iter()
        .zip(&survey.traffic)
        .map(|(e, t)| {
            let n: u32 = t.values().sum();
            let name = e.name.map_or("", |n| &g.names[n as usize]);
            n > 0
                && e.class > RoadClass::Motorway
                && e.class <= RoadClass::Residential
                && !e.tunnel
                && !busways::center_running(e)
                && (if only.is_empty() {
                    n >= trips
                } else {
                    only.iter().any(|o| o == name)
                })
        })
        .collect();
    let used = (0..take.len()).filter(|&i| take[i]);
    let near = cells(used.map(|i| &survey.lines[i][..]));
    let ways = survey.ways();
    let reader = Reader {
        data,
        source,
        survey: &survey,
        index: curbs::index(&ways),
        ways,
        curbs: Curbs::new(&pavement::load(data)?, &near),
    };
    let chains = chains(&survey, &take);
    info!("{} stretches", chains.len());
    // Threads of their own, because a rayon worker that waits for the pool that
    // downloads would start on the next stretch, and nest without end.
    let next = AtomicUsize::new(0);
    let work = || {
        let mut rows = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let Some(c) = chains.get(n) else {
                return rows;
            };
            if n % 1000 == 999 {
                info!("{n} of {}", chains.len());
            }
            match reader.read(c) {
                Ok(r) => rows.extend(r),
                Err(e) => warn!("{e:#}"),
            }
        }
    };
    let mut rows: Vec<Row> = std::thread::scope(|s| {
        let all: Vec<_> = (0..rayon::current_num_threads())
            .map(|_| s.spawn(work))
            .collect();
        all.into_iter()
            .flat_map(|t| t.join().expect("a reader panicked"))
            .collect()
    });
    rows.sort_by(|a, b| {
        b.trips
            .cmp(&a.trips)
            .then_with(|| a.street.cmp(&b.street))
            .then(a.ends[0].x.total_cmp(&b.ends[0].x))
    });
    let mut text =
        String::from("street\tfrom_lat\tfrom_lon\tto_lat\tto_lon\tlanes\tcaptured\tstripes");
    text += if gain.is_none() {
        "\tgain\tmeters\ttrips\tclass\twidth\tshared\tmap\tcost\n"
    } else {
        "\n"
    };
    for r in rows.iter().filter(|r| gain.is_none_or(|g| r.gain >= g)) {
        let [[la, lo], [lb, lp]] = r.ends.map(degrees);
        write!(
            text,
            "{}\t{la:.6}\t{lo:.6}\t{lb:.6}\t{lp:.6}\t{}\t{}\t{}",
            r.street,
            lanes::spell(&r.seen),
            r.captured,
            r.stripes
        )?;
        if gain.is_none() {
            write!(text, "\t{:.1}\t{}", r.gain, r.notes)?;
        }
        text.push('\n');
    }
    std::fs::write(out, text)?;
    Ok(())
}
