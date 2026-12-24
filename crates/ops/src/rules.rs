//! Loads rule books such as `operating_rules.toml`, and evaluates rules
//! against facts.

use std::collections::{BTreeMap, BTreeSet};

use crate::operations::describe_deviation;
use anyhow::{Context, Result, bail, ensure};
use rtd_core::assets;
use serde::{Deserialize, Serialize};

const BUS_RULES: &str = "service/operating_rules.toml";
/// Follows the format of the bus rules, and shares their severity table.
const RAIL_RULES: &str = "service/rail_rules.toml";
const EXTRA_RULES: &str = include_str!("../rules.toml");

/// Bus rules which concern the operator instead of the bus, and which the rail
/// rules leave out.
const RAIL_SHARES: &[&str] = &[
    "hours-of-service",
    "phone-stowed",
    "timepoint-late",
    "relief-on-time",
    "connection-in-sight",
    "connection-hold",
    "customers-seated",
    "lost-and-found-sweep",
    "defects-reported",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Advice,
    Counseling,
    ClassC,
    ClassB,
    ClassA,
}

impl Severity {
    /// The class for a repeat within the discipline window.
    pub fn escalated(self) -> Self {
        match self {
            Self::Advice => Self::Advice,
            Self::Counseling => Self::ClassC,
            Self::ClassC => Self::ClassB,
            Self::ClassB | Self::ClassA => Self::ClassA,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Advice => "advice",
            Self::Counseling => "counseling memo",
            Self::ClassC => "Class C",
            Self::ClassB => "Class B",
            Self::ClassA => "Class A",
        }
    }
}

/// Who says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Rtd,
    Law,
    /// Other agencies, or studies.
    Practice,
    Game,
}

/// Confidence in the measurable condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Assumed,
    Inferred,
    Confirmed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Duty,
    Schedule,
    Stop,
    Accessibility,
    Fare,
    Driving,
    Comfort,
    // Rail rules only.
    Speed,
    Signals,
    Crossings,
    Station,
    WorkZones,
    Equipment,
}

impl Category {
    /// RTD's performance code gives unsafe driving more points.
    fn unsafe_driving(self) -> bool {
        matches!(
            self,
            Self::Driving | Self::Speed | Self::Signals | Self::Crossings | Self::WorkZones
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Range([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Op {
    #[serde(rename = "<=")]
    AtMost,
    #[serde(rename = ">=")]
    AtLeast,
    #[serde(rename = "<")]
    Below,
    #[serde(rename = ">")]
    Above,
    #[serde(rename = "==")]
    Equal,
    #[serde(rename = "between")]
    Between,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub metric: String,
    pub op: Op,
    pub value: Value,
    pub unit: String,
    #[serde(default)]
    pub when: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Bands {
    pub good: f64,
    pub fair: f64,
    pub harsh: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub title: String,
    /// What the player reads while driving, when the title does not say what
    /// to do.
    pub say: Option<String>,
    pub category: Category,
    pub trigger: String,
    /// `light-rail` or `commuter-rail`; empty for buses.
    #[serde(default)]
    pub modes: Vec<String>,
    pub threshold: Option<Requirement>,
    pub require: Vec<Requirement>,
    pub bands: Option<Bands>,
    pub severity: Severity,
    /// RTD gives the class as an example.  Otherwise the class is the game's.
    pub severity_stated: bool,
    pub basis: Basis,
    pub confidence: Confidence,
    pub source: String,
    #[serde(default)]
    pub cite: String,
    pub explanation: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Source {
    pub title: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Points {
    points: u32,
    unsafe_points: u32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Discipline {
    pub window_months: i32,
    pub jeopardy_points: u32,
    pub termination_points: u32,
    pub repeat_escalates: bool,
}

/// How RTD counts a departure as on time.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct OnTime {
    pub early_tolerance_s: f64,
    pub late_tolerance_s: f64,
    pub benchmark: Benchmark,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Benchmark {
    pub local: f64,
    pub regional: f64,
    pub all: f64,
}

#[derive(Deserialize)]
struct RuleFile {
    #[serde(default)]
    sources: BTreeMap<String, Source>,
    #[serde(default)]
    severity: BTreeMap<Severity, Points>,
    discipline: Option<Discipline>,
    on_time: Option<OnTime>,
    #[serde(default)]
    rule: Vec<Rule>,
}

#[derive(Clone, Debug)]
pub struct RuleBook {
    pub rules: Vec<Rule>,
    pub sources: BTreeMap<String, Source>,
    pub discipline: Discipline,
    pub on_time: OnTime,
    severity: BTreeMap<Severity, Points>,
}

impl RuleBook {
    /// The share of the dry speed which suits a road with a tag, e.g.,
    /// `road_icy`.
    pub(crate) fn surface_speed(&self, tag: &str) -> Option<f64> {
        let rule = self.get("speed-weather")?;
        let r = rule
            .require
            .iter()
            .find(|r| r.when.iter().any(|w| w == tag))?;
        match r.value {
            Value::Number(v) => Some(v),
            _ => None,
        }
    }

    pub fn bus() -> Result<Self> {
        Self::combine([assets::load(BUS_RULES)?, toml::from_str(EXTRA_RULES)?])
    }

    pub fn rail(commuter: bool) -> Result<Self> {
        let mut bus: RuleFile = assets::load(BUS_RULES)?;
        bus.rule.retain(|r| RAIL_SHARES.contains(&r.id.as_str()));
        let mut rail: RuleFile = assets::load(RAIL_RULES)?;
        let mode = if commuter {
            "commuter-rail"
        } else {
            "light-rail"
        };
        rail.rule.retain(|r| r.modes.iter().any(|m| m == mode));
        let mut extra: RuleFile = toml::from_str(EXTRA_RULES)?;
        extra
            .rule
            .retain(|r| matches!(r.id.as_str(), "emergency-help" | "hold-instruction"));
        Self::combine([bus, rail, extra])
    }

    fn combine<const N: usize>(files: [RuleFile; N]) -> Result<Self> {
        let mut rules: Vec<Rule> = Vec::new();
        let mut sources = BTreeMap::new();
        let mut severity = BTreeMap::new();
        let (mut discipline, mut on_time) = (None, None);
        for file in files {
            rules.extend(file.rule);
            sources.extend(file.sources);
            severity.extend(file.severity);
            discipline = discipline.or(file.discipline);
            on_time = on_time.or(file.on_time);
        }
        let mut ids = BTreeSet::new();
        for rule in &rules {
            ensure!(ids.insert(&rule.id), "two rules are named {}", rule.id);
            ensure!(
                sources.contains_key(&rule.source),
                "{} cites the unknown source {}",
                rule.id,
                rule.source
            );
            ensure!(
                severity.contains_key(&rule.severity),
                "{} has a severity without points",
                rule.id
            );
            for entry in rule.require.iter().chain(&rule.threshold) {
                to_si(1.0, &entry.unit).with_context(|| rule.id.clone())?;
                ensure!(
                    (entry.op == Op::Between) == matches!(entry.value, Value::Range(_)),
                    "{} needs a range exactly when the operator is `between`",
                    rule.id
                );
            }
        }
        Ok(Self {
            rules,
            sources,
            severity,
            discipline: discipline.context("no [discipline] table")?,
            on_time: on_time.context("no [on_time] table")?,
        })
    }

    pub fn get(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    pub fn points(&self, severity: Severity, category: Category) -> u32 {
        let Some(p) = self.severity.get(&severity) else {
            return 0;
        };
        if category.unsafe_driving() {
            p.unsafe_points
        } else {
            p.points
        }
    }

    /// Evaluates every rule with `trigger`.
    pub fn check<'a>(
        &'a self,
        trigger: &'a str,
        facts: &'a Facts,
    ) -> impl Iterator<Item = Outcome<'a>> {
        self.rules
            .iter()
            .filter(move |r| r.trigger == trigger)
            .map(move |r| r.evaluate(facts))
    }
}

pub(crate) const MPH: f64 = 0.44704;

/// Seconds, meters, m/s, or a bare number.
fn to_si(value: f64, unit: &str) -> Result<f64> {
    Ok(value
        * match unit {
            "s" | "m" | "m/s" | "m/s2" | "m/s3" | "ratio" | "count" | "bool" => 1.0,
            "min" => 60.0,
            "h" => 3600.0,
            "ft" => 0.3048,
            "in" => 0.0254,
            "mph" => MPH,
            other => bail!("unknown unit {other}"),
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact {
    Number(f64),
    Bool(bool),
}

/// What was measured when a trigger occurred, in SI units.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    metrics: BTreeMap<String, Fact>,
    tags: BTreeSet<String>,
}

impl Facts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn number(mut self, metric: &str, value: impl Into<Option<f64>>) -> Self {
        if let Some(v) = value.into() {
            self.metrics.insert(metric.into(), Fact::Number(v));
        }
        self
    }

    pub fn bool(mut self, metric: &str, value: impl Into<Option<bool>>) -> Self {
        if let Some(v) = value.into() {
            self.metrics.insert(metric.into(), Fact::Bool(v));
        }
        self
    }

    pub fn merge(&mut self, other: Self) {
        self.metrics.extend(other.metrics);
        self.tags.extend(other.tags);
    }

    /// Sets `name`, or `not_name` when the condition is known to be false.
    pub fn tag(mut self, name: &str, value: impl Into<Option<bool>>) -> Self {
        match value.into() {
            Some(true) => self.tags.insert(name.into()),
            Some(false) => self.tags.insert(format!("not_{name}")),
            None => false,
        };
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    pub metric: String,
    /// In `unit`, or 0 and 1 for a bool.
    pub observed: f64,
    pub required: String,
    pub unit: String,
    /// How far past the limit, in SI units; infinite for a bool.
    pub excess: f64,
}

impl Measurement {
    /// For example, `approach speed 28 mph (at most 25 mph)`.
    pub fn describe(&self) -> String {
        let name = self.metric.replace('_', " ");
        match (self.metric.as_str(), self.unit.as_str()) {
            (_, "bool") => {
                let seen = if self.observed > 0.5 { "yes" } else { "no" };
                return format!("{name}: {seen}");
            }
            ("schedule_deviation", "s") => return describe_deviation(self.observed),
            ("speed_over_dry_speed", _) => {
                return format!("{:.0}% of the speed for a dry road", 100.0 * self.observed);
            }
            ("stop_distance_to_nearest_rail", _) if self.observed == 0.0 => {
                return "no stop before the rails".into();
            }
            _ => {}
        }
        let unit = match self.unit.as_str() {
            "count" | "ratio" => String::new(),
            unit => format!(" {unit}"),
        };
        let observed = trim(self.observed);
        if self.required == "0" {
            format!("{name} {observed}{unit}")
        } else {
            format!("{name} {observed}{unit} ({}{unit})", self.required)
        }
    }
}

fn trim(v: f64) -> String {
    let text = if v.abs() >= 20.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    text.strip_suffix(".0").map(Into::into).unwrap_or(text)
}

#[derive(Clone, Debug)]
pub struct Outcome<'a> {
    pub rule: &'a Rule,
    pub failed: Vec<Measurement>,
    pub passed: u32,
    /// Applicable metrics which the game did not supply.
    pub unknown: Vec<&'a str>,
}

impl Outcome<'_> {
    pub fn complied(&self) -> bool {
        self.failed.is_empty() && self.passed > 0
    }
}

impl Requirement {
    fn applies(&self, facts: &Facts) -> bool {
        self.when.iter().all(|t| facts.tags.contains(t))
    }

    /// `None` when the metric is missing.
    pub fn holds(&self, facts: &Facts) -> Option<bool> {
        let si = |v| to_si(v, &self.unit).unwrap_or(v);
        // Absorbs rounding from unit conversions.
        const EPS: f64 = 1e-6;
        Some(match (facts.metrics.get(&self.metric)?, self.value) {
            (Fact::Bool(a), Value::Bool(b)) => *a == b,
            (Fact::Number(a), Value::Range([low, high])) => {
                (si(low) - EPS..=si(high) + EPS).contains(a)
            }
            (Fact::Number(a), Value::Number(b)) => {
                let b = si(b);
                match self.op {
                    Op::AtMost => *a <= b + EPS,
                    Op::AtLeast => *a >= b - EPS,
                    Op::Below => *a < b,
                    Op::Above => *a > b,
                    Op::Equal | Op::Between => (a - b).abs() <= EPS,
                }
            }
            _ => return None,
        })
    }

    fn measure(&self, facts: &Facts) -> Measurement {
        // The studies on comfort give SI units, and the player reads mph.
        let (scale, unit) = match self.unit.as_str() {
            "m/s2" => (1.0 / MPH, "mph per second"),
            "m/s3" => (1.0 / MPH, "mph per second squared"),
            unit => (1.0, unit),
        };
        let trim = |v: f64| trim(scale * v);
        let observed = match facts.metrics.get(&self.metric) {
            Some(Fact::Bool(b)) => f64::from(*b),
            Some(Fact::Number(n)) => scale * n / to_si(1.0, &self.unit).unwrap_or(1.0),
            None => f64::NAN,
        };
        let required = match (self.value, self.op) {
            (Value::Bool(b), _) => if b { "yes" } else { "no" }.into(),
            (Value::Range([low, high]), _) => format!("{} to {}", trim(low), trim(high)),
            (Value::Number(0.0), Op::AtMost) => "0".into(),
            (Value::Number(v), op) => {
                let words = match op {
                    Op::AtMost => "at most ",
                    Op::AtLeast => "at least ",
                    Op::Below => "below ",
                    Op::Above => "above ",
                    Op::Equal | Op::Between => "",
                };
                format!("{words}{}", trim(v))
            }
        };
        let si = |v| to_si(v, &self.unit).unwrap_or(v);
        let excess = match (facts.metrics.get(&self.metric), self.value) {
            (Some(Fact::Number(a)), Value::Number(b)) => (a - si(b)).abs(),
            (Some(Fact::Number(a)), Value::Range([low, high])) => (si(low) - a).max(a - si(high)),
            _ => f64::INFINITY,
        };
        Measurement {
            metric: self.metric.clone(),
            observed,
            required,
            unit: unit.into(),
            excess,
        }
    }
}

impl Rule {
    pub fn evaluate(&self, facts: &Facts) -> Outcome<'_> {
        let mut out = Outcome {
            rule: self,
            failed: Vec::new(),
            passed: 0,
            unknown: Vec::new(),
        };
        if self
            .threshold
            .as_ref()
            .is_some_and(|t| t.holds(facts) != Some(true))
        {
            return out;
        }
        for entry in self.require.iter().filter(|r| r.applies(facts)) {
            match entry.holds(facts) {
                Some(true) => out.passed += 1,
                Some(false) => out.failed.push(entry.measure(facts)),
                None => out.unknown.push(&entry.metric),
            }
        }
        out
    }

    /// Where the penalty comes from, in a sentence for the player.
    pub fn penalty_note(&self) -> &'static str {
        match (self.severity, self.severity_stated) {
            (Severity::Advice, _) => "Coaching only: no points.",
            (_, true) => "RTD's performance code gives this class as an example.",
            (_, false) => "RTD does not publish the class for this rule, so the game assumes one.",
        }
    }

    /// Where the limit comes from, in a sentence for the player.
    pub fn basis_note(&self) -> &'static str {
        match (self.basis, self.confidence) {
            (Basis::Rtd, Confidence::Confirmed) => "RTD publishes the rule and the limit.",
            (Basis::Rtd, _) => "RTD publishes the rule.  The game sets the exact limit.",
            (Basis::Law, _) => "The law sets the rule.",
            (Basis::Practice, Confidence::Assumed) => {
                "Game setting based on research about standing customers, not RTD policy."
            }
            (Basis::Practice, _) => {
                "The limit comes from other agencies or studies, not from RTD policy."
            }
            (Basis::Game, _) => "Game setting, not RTD policy.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_apply_only_when_every_tag_holds() {
        let book = RuleBook::bus().unwrap();
        let rule = book.get("timepoint-early").unwrap();
        let facts = |free| {
            Facts::new()
                .number("schedule_deviation", -90.0)
                .tag("free_running", free)
        };
        assert_eq!(rule.evaluate(&facts(Some(false))).failed[0].observed, -90.0);
        for free in [Some(true), None] {
            let out = rule.evaluate(&facts(free));
            assert!(out.failed.is_empty() && !out.complied());
        }
    }

    #[test]
    fn units_convert_and_missing_metrics_are_unknown() {
        let book = RuleBook::bus().unwrap();
        let rule = book.get("railroad-stop").unwrap();
        let facts = Facts::new()
            .number("stop_distance_to_nearest_rail", 5.0)
            .number("approach_speed", 12.0)
            .tag("railroad_stop_required", true);
        let out = rule.evaluate(&facts);
        assert_eq!(out.passed, 1);
        assert_eq!(out.failed.len(), 1);
        assert_eq!(out.failed[0].metric, "approach_speed");
        assert_eq!(out.unknown, ["hazards_on_distance", "looked_both_ways"]);
    }

    #[test]
    fn shipped_rail_rules_parse_for_each_mode() {
        for commuter in [false, true] {
            assert!(
                RuleBook::rail(commuter)
                    .unwrap()
                    .get("phone-stowed")
                    .is_some()
            );
        }
    }

    #[test]
    fn driving_rules_carry_the_unsafe_points() {
        let book = RuleBook::bus().unwrap();
        assert_eq!(book.points(Severity::ClassB, Category::Driving), 5);
        assert_eq!(book.points(Severity::ClassB, Category::Duty), 4);
    }
}
