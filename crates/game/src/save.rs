//! A shift in progress, kept on disk so that a crash or a break loses at most
//! the current stretch between stops.

use std::path::PathBuf;

use anyhow::{Context, Result};
use jiff::civil::Date;
use rtd_core::time::ServiceTime;
use rtd_ops::career::{Career, ShiftRecord};
use rtd_ops::output::Phase;
use serde::{Deserialize, Serialize};

use crate::data::Catalog;
use crate::files;
use crate::headless::WorkArgs;
use crate::job::Job;
use crate::sim::Sim;
use crate::sim::leg::LegKind;
use crate::weather;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// For the menu.
    pub title: String,
    date: Date,
    /// GTFS id, which survives a rebuild of the packs.
    trip: String,
    stop: usize,
    /// Curated id of a vehicle type which replaces the schedule's.
    vehicle: Option<String>,
    weather: weather::Choice,
    seed: u64,
    /// The record until the save.
    #[serde(default)]
    pub earned: Option<ShiftRecord>,
}

fn path() -> PathBuf {
    files::config_dir().join("shift.toml")
}

impl Saved {
    pub fn load() -> Option<Self> {
        let text = std::fs::read_to_string(path()).ok()?;
        toml::from_str(&text)
            .inspect_err(|e| tracing::warn!("ignoring the saved shift: {e}"))
            .ok()
    }

    /// `None` where a shift cannot resume, e.g., before the first trip.
    /// `earlier` is what the player had earned when the shift last resumed.
    pub fn new(sim: &Sim, earlier: Option<&ShiftRecord>) -> Option<Self> {
        if sim.free() {
            return None;
        }
        let (Phase::InService { trip } | Phase::Layover { trip }) = sim.ops.phase() else {
            return None;
        };
        if sim.leg.kind != LegKind::Trip(trip) {
            return None;
        }
        let plan = sim.ops.trip_plan(trip);
        let stop = sim.ops.tracker().and_then(|t| t.next_stop()).unwrap_or(0);
        let stop = stop.min(plan.stops.len().saturating_sub(2));
        let record = sim.ops.debrief(&Career::default()).record;
        Some(Self {
            title: format!(
                "{} to {}, at {}",
                plan.route, plan.headsign, plan.stops[stop].name
            ),
            date: sim.job.date,
            trip: sim.trip_id(trip),
            stop,
            vehicle: sim.job.spec.map(|_| sim.spec.id.clone()),
            weather: sim.job.weather,
            seed: sim.job.seed,
            earned: Some(merge(earlier, record)),
        })
    }

    pub fn job(&self, catalog: &Catalog) -> Result<Job> {
        let job = WorkArgs {
            route: String::new(),
            date: Some(self.date),
            time: ServiceTime(0),
            trip: Some(self.trip.clone()),
            headsign: None,
            weather: self.weather,
            report: false,
            seed: Some(self.seed),
        }
        .job(catalog)
        .context("the schedule no longer has the saved trip")?;
        let specs = &catalog.schedule.curated.specs;
        let spec = self
            .vehicle
            .as_ref()
            .and_then(|id| specs.iter().position(|s| s.id == *id))
            .map(|i| rtd_schedule::SpecIx(i as u16));
        Ok(Job {
            stop: self.stop,
            spec,
            ..job
        })
    }

    pub fn write(&self) -> Result<()> {
        let text = toml::to_string_pretty(self).context("encoding the shift")?;
        files::write_atomic(&path(), text.as_bytes())
    }

    pub fn delete() {
        if !files::protected() {
            let _ = std::fs::remove_file(path());
        }
    }
}

/// One record for a shift which was played in parts.
pub fn merge(earlier: Option<&ShiftRecord>, now: ShiftRecord) -> ShiftRecord {
    let Some(e) = earlier else { return now };
    let mut routes = e.routes.clone();
    routes.extend(now.routes.iter().filter(|r| !e.routes.contains(r)).cloned());
    let mut charges = e.charges.clone();
    for c in now.charges {
        match charges.iter_mut().find(|x| x.rule == c.rule) {
            Some(x) => {
                x.times += c.times;
                x.points = x.points.max(c.points);
            }
            None => charges.push(c),
        }
    }
    ShiftRecord {
        routes,
        trips: e.trips + now.trips,
        hours: e.hours + now.hours,
        departures: e.departures + now.departures,
        on_time: e.on_time + now.on_time,
        complaints: e.complaints + now.complaints,
        commendations: e.commendations + now.commendations,
        charges,
        ..now
    }
}
