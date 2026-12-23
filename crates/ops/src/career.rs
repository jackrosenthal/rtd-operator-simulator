//! The operator's record across shifts, saved to disk.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use jiff::ToSpan;
use jiff::civil::Date;
use rtd_core::pack::data_dir;
use serde::{Deserialize, Serialize};

use crate::rules::{Discipline, Severity};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Career {
    pub shifts: Vec<ShiftRecord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShiftRecord {
    pub date: Date,
    pub run: String,
    pub vehicle: String,
    pub routes: Vec<String>,
    pub trips: u32,
    pub hours: f64,
    pub departures: u32,
    pub on_time: u32,
    pub complaints: u32,
    pub commendations: u32,
    #[serde(default)]
    pub charges: Vec<Charge>,
}

/// One rule's penalty for a shift, however often the operator broke the rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Charge {
    pub rule: String,
    pub title: String,
    pub times: u32,
    pub severity: Severity,
    pub points: u32,
    /// RTD publishes the class.
    pub severity_stated: bool,
    /// A violation of the same rule within the window raised the class.
    pub repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    Good,
    /// Ten points put the job in jeopardy.
    Jeopardy,
    /// Eleven points may end employment.
    Termination,
}

impl Career {
    pub fn default_path() -> PathBuf {
        data_dir().join("career.toml")
    }

    /// An empty record when the file does not exist.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Renaming keeps the old record when the write fails.
        let partial = path.with_extension("toml.part");
        std::fs::write(&partial, toml::to_string_pretty(self)?)
            .and_then(|()| std::fs::rename(&partial, path))
            .with_context(|| format!("writing {}", path.display()))
    }

    /// Shifts in the window which ends on `date`.
    fn window(&self, date: Date, d: &Discipline) -> impl Iterator<Item = &ShiftRecord> {
        let from = date.saturating_sub(d.window_months.months());
        self.shifts
            .iter()
            .filter(move |s| s.date > from && s.date <= date)
    }

    pub fn points(&self, date: Date, d: &Discipline) -> u32 {
        self.window(date, d)
            .flat_map(|s| &s.charges)
            .map(|c| c.points)
            .sum()
    }

    /// Whether an earlier shift in the window broke the rule.
    pub fn repeats(&self, rule: &str, date: Date, d: &Discipline) -> bool {
        self.window(date, d)
            .flat_map(|s| &s.charges)
            .any(|c| c.rule == rule && c.severity > Severity::Advice)
    }
}

pub fn standing(points: u32, d: &Discipline) -> Standing {
    match points {
        p if p >= d.termination_points => Standing::Termination,
        p if p >= d.jeopardy_points => Standing::Jeopardy,
        _ => Standing::Good,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::RuleBook;

    fn shift(date: &str, points: u32) -> ShiftRecord {
        ShiftRecord {
            date: date.parse().unwrap(),
            run: "1501".into(),
            vehicle: "6501".into(),
            routes: vec!["15".into()],
            trips: 2,
            hours: 3.0,
            departures: 12,
            on_time: 11,
            complaints: 0,
            commendations: 1,
            charges: vec![Charge {
                rule: "speed-limit".into(),
                title: "Obey the speed limit".into(),
                times: 1,
                severity: Severity::ClassC,
                points,
                severity_stated: true,
                repeat: false,
            }],
        }
    }

    #[test]
    fn points_expire_after_a_year() {
        let d = RuleBook::bus().unwrap().discipline;
        let career = Career {
            shifts: vec![
                shift("2025-12-22", 6),
                shift("2025-12-23", 5),
                shift("2026-12-22", 5),
            ],
        };
        let today = "2026-12-22".parse().unwrap();
        assert_eq!(career.points(today, &d), 10);
        assert_eq!(standing(10, &d), Standing::Jeopardy);
        assert!(!career.repeats("speed-limit", "2028-01-01".parse().unwrap(), &d));
    }

    #[test]
    fn record_survives_a_round_trip() {
        let career = Career {
            shifts: vec![shift("2026-12-22", 2)],
        };
        let dir = std::env::temp_dir().join(format!("rtd-ops-career-{}", std::process::id()));
        let path = dir.join("career.toml");
        assert_eq!(Career::load(&path).unwrap(), Career::default());
        career.save(&path).unwrap();
        let loaded = Career::load(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, career);
    }
}
