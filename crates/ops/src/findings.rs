//! Violations and commendations, with the evidence behind them.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::rules::{Basis, Category, Confidence, Facts, Measurement, Rule, RuleBook, Severity};

/// One reading of the vehicle, kept as evidence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub time: f64,
    pub speed: f32,
    pub acceleration: f32,
    pub speed_limit: Option<f32>,
    pub lead_gap: Option<f32>,
    pub deviation: Option<f64>,
    pub doors_open: bool,
    pub hazard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub title: String,
    pub category: Category,
    pub start: f64,
    pub end: f64,
    pub place: String,
    /// Index into the shift's trips.
    pub trip: Option<usize>,
    pub measured: Vec<Measurement>,
    /// What the readings leave out.  For example, `1 customer waiting`.
    pub context: Option<String>,
    pub severity: Severity,
    /// RTD publishes the class.  When false, tell the player.
    pub severity_stated: bool,
    pub basis: Basis,
    pub confidence: Confidence,
    pub explanation: String,
    /// Where the limit and the penalty come from, and which game tolerances
    /// applied.
    pub notes: Vec<String>,
    /// Why the finding does not count.
    pub excused: Option<String>,
    /// Another finding which already covers the same mistake.
    pub absorbed_by: Option<usize>,
    pub evidence: Vec<Sample>,
}

/// The rule's title, with the readings when the readings add something.
fn summary(title: &str, measured: &[Measurement], context: Option<&str>) -> String {
    let mut parts: Vec<String> = context.map(Into::into).into_iter().collect();
    // The title of a yes-or-no rule already says what went wrong.
    if measured.len() > 1 || measured.iter().any(|m| m.unit != "bool") {
        parts.extend(measured.iter().map(Measurement::describe));
    }
    if parts.is_empty() {
        format!("{title}.")
    } else {
        format!("{title}: {}.", parts.join(", "))
    }
}

impl Finding {
    /// One line for the player.
    pub fn summary(&self) -> String {
        summary(&self.title, &self.measured, self.context.as_deref())
    }

    pub fn counts(&self) -> bool {
        self.excused.is_none() && self.absorbed_by.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commendation {
    pub time: f64,
    pub place: String,
    pub trip: Option<usize>,
    pub title: String,
    pub detail: String,
}

/// Game settings which keep readings from flapping.  RTD publishes none of
/// the values.
#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    /// How far past the limit counts, in SI units.
    pub margin: f64,
    /// Seconds a continuous violation must last.
    pub onset: f64,
    /// Seconds of compliance which end a violation.
    pub release: f64,
}

const MPH: f64 = 0.44704;

pub fn tolerance(rule: &str) -> Tolerance {
    let (margin, onset, release) = match rule {
        "speed-limit" => (3.0 * MPH, 3.0, 5.0),
        "speed-station" | "speed-16th-street" | "chains-speed" => (2.0 * MPH, 3.0, 5.0),
        "speed-turn" => (3.0 * MPH, 0.0, 0.0),
        "lr-posted-speed"
        | "lr-overspeed-trip"
        | "lr-downtown-speed"
        | "lr-crossover-speed"
        | "lr-auxiliary-speed"
        | "lr-yard-speed"
        | "lr-restricted-speed"
        | "cr-line-speed" => (2.0 * MPH, 3.0, 5.0),
        "lr-deadman" => (0.0, 1.0, 1.0),
        "lr-headlights" => (0.0, 30.0, 5.0),
        "smooth-ride" => (0.0, 0.3, 2.0),
        "lr-no-early-departure" | "cr-turnback" => (10.0, 0.0, 0.0),
        "lr-red-signal-call" => (10.0, 0.0, 0.0),
        "speed-weather" => (0.05, 5.0, 5.0),
        "bus-on-shoulder" | "express-lane-speed" => (2.0 * MPH, 5.0, 5.0),
        "doors-stopped" | "bay-closed" => (0.3, 0.5, 2.0),
        "chain-law" => (0.0, 10.0, 120.0),
        "speed-mountain-snow" => (0.03, 5.0, 10.0),
        "following-distance" | "following-room" | "following-snow" => (0.5, 6.0, 3.0),
        "smooth-acceleration" | "smooth-braking" => (0.0, 0.3, 2.0),
        "smooth-jerk" => (0.0, 0.1, 2.0),
        "smooth-cornering" => (0.0, 0.5, 2.0),
        "stop-position" => (0.3, 0.0, 0.0),
        "timepoint-early" => (10.0, 0.0, 0.0),
        "pull-out-on-time" => (60.0, 0.0, 0.0),
        "seat-belt" => (0.0, 3.0, 1.0),
        "phone-stowed" => (0.0, 1.0, 5.0),
        "interior-lights" => (0.0, 60.0, 5.0),
        _ => (0.0, 0.0, 1.0),
    };
    Tolerance {
        margin,
        onset,
        release,
    }
}

impl Tolerance {
    fn note(&self, unit: &str) -> Option<String> {
        let margin = match unit {
            _ if self.margin == 0.0 => None,
            "mph" => Some(format!("{:.0} mph", self.margin / MPH)),
            "s" => Some(format!("{} s", self.margin)),
            _ => None,
        };
        let onset = (self.onset >= 1.0).then(|| format!("{:.0} s", self.onset));
        Some(match (margin, onset) {
            (Some(m), Some(o)) => {
                format!("Game tolerance: counts only past the limit by {m}, for {o}.")
            }
            (Some(m), None) => format!("Game tolerance: counts only past the limit by {m}."),
            (None, Some(o)) => format!("Game tolerance: counts only after {o}."),
            (None, None) => return None,
        })
    }
}

/// Rules which one mistake can break together.  Only the most severe counts.
const CAUSES: &[&[&str]] = &[
    &[
        "speed-limit",
        "speed-weather",
        "speed-mountain-snow",
        "speed-station",
        "speed-16th-street",
        "speed-turn",
        "chains-speed",
        "bus-on-shoulder",
        "smooth-cornering",
    ],
    &["smooth-acceleration", "smooth-braking", "smooth-jerk"],
    &["railroad-active", "railroad-stop"],
    &[
        "preventable-collision",
        "red-light",
        "following-distance",
        "following-room",
        "following-snow",
        "speed-limit",
        "speed-weather",
        "speed-mountain-snow",
        "speed-turn",
        "yield-pedestrian",
        "pass-bicyclist",
        "stopped-gap",
        "smooth-braking",
        "smooth-jerk",
        "curb-strike",
    ],
    &["pass-up", "missed-stop", "stop-announcements"],
    &["pretrip-complete", "ramp-cycled"],
    &[
        "lr-posted-speed",
        "lr-overspeed-trip",
        "lr-downtown-speed",
        "lr-crossover-speed",
        "lr-auxiliary-speed",
        "lr-yard-speed",
        "lr-restricted-speed",
        "lr-exposition-curve",
    ],
    &["lr-red-signal", "lr-red-signal-bypass"],
    &["lr-gates-down", "lr-crossing-failed", "lr-crossing-horn"],
    &["cr-crossing-failed", "cr-crossing-horn", "cr-quiet-zone"],
    &["lr-no-early-departure", "timepoint-early", "cr-turnback"],
    &["following-distance", "following-room", "following-snow"],
    &["bay-closed", "bay-check", "bay-customer"],
    &["report-late-15", "report-late-terminal-departure"],
    &["hold-instruction", "connection-hold", "timepoint-early"],
    &["connection-in-sight", "connection-hold", "night-meet"],
];
const SAME_CAUSE_WINDOW: f64 = 10.0;

/// Where and when a check happens.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub time: f64,
    pub place: String,
    pub trip: Option<usize>,
}

#[derive(Clone, Debug, Default)]
struct Watch {
    bad_since: Option<f64>,
    good_since: Option<f64>,
    worst: Vec<Measurement>,
    scene: Scene,
    reported: bool,
}

/// How often each rule was checked, for the debrief.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coverage {
    pub checks: u32,
    pub complied: u32,
    /// Metrics the game did not supply.
    pub unknown: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Ledger {
    pub book: RuleBook,
    pub findings: Vec<Finding>,
    pub commendations: Vec<Commendation>,
    pub coverage: BTreeMap<String, Coverage>,
    watches: BTreeMap<String, Watch>,
    samples: VecDeque<Sample>,
}

/// Something new for the player.
#[derive(Clone, Debug, PartialEq)]
pub enum LedgerEvent {
    /// A continuous violation began, and correcting the problem now keeps the
    /// violation short.
    Warning { rule: String, text: String },
    /// Index into the findings.
    Filed(usize),
}

impl Ledger {
    pub fn new(book: RuleBook) -> Self {
        Self {
            book,
            findings: Vec::new(),
            commendations: Vec::new(),
            coverage: BTreeMap::new(),
            watches: BTreeMap::new(),
            samples: VecDeque::new(),
        }
    }

    pub fn sample(&mut self, sample: Sample) {
        if self
            .samples
            .back()
            .is_none_or(|s| sample.time - s.time >= 0.5)
        {
            self.samples.push_back(sample);
            while self
                .samples
                .front()
                .is_some_and(|s| sample.time - s.time > 60.0)
            {
                self.samples.pop_front();
            }
        }
    }

    /// Checks the rules of a trigger which happens at one moment.  `adjust`
    /// may excuse a finding, or change the severity, before filing.
    pub fn check(
        &mut self,
        trigger: &str,
        facts: &Facts,
        scene: &Scene,
        mut adjust: impl FnMut(&mut Finding),
    ) -> Vec<LedgerEvent> {
        let mut new = Vec::new();
        for out in self.book.check(trigger, facts) {
            let limit = tolerance(&out.rule.id).margin;
            let failed: Vec<Measurement> = out
                .failed
                .into_iter()
                .filter(|m| m.excess > limit)
                .collect();
            tally(
                &mut self.coverage,
                out.rule,
                failed.is_empty(),
                out.passed,
                &out.unknown,
            );
            if !failed.is_empty() {
                new.push(finding(out.rule, failed, scene));
            }
        }
        new.into_iter()
            .map(|mut f| {
                adjust(&mut f);
                LedgerEvent::Filed(self.file(f))
            })
            .collect()
    }

    /// Checks the rules of a trigger which lasts.  Call every tick while the
    /// trigger holds; `now` also closes the watches which no longer apply.
    pub fn watch(&mut self, triggers: &[(&str, Facts)], scene: &Scene) -> Vec<LedgerEvent> {
        let now = scene.time;
        let mut events = Vec::new();
        let mut closed = Vec::new();
        for rule in &self.book.rules {
            let state = triggers.iter().find(|(t, _)| *t == rule.trigger);
            let limits = tolerance(&rule.id);
            let failed: Vec<Measurement> = match state {
                Some((_, facts)) => {
                    let out = rule.evaluate(facts);
                    let failed: Vec<_> = out
                        .failed
                        .into_iter()
                        .filter(|m| m.excess > limits.margin)
                        .collect();
                    if failed.is_empty() && (out.passed > 0 || !out.unknown.is_empty()) {
                        let c = self.coverage.entry(rule.id.clone()).or_default();
                        if c.checks == 0 {
                            c.checks = 1;
                            c.complied = u32::from(out.passed > 0);
                        }
                        note_unknown(c, &out.unknown);
                    }
                    failed
                }
                None if self.watches.contains_key(&rule.id) => Vec::new(),
                None => continue,
            };
            let watch = self.watches.entry(rule.id.clone()).or_default();
            if failed.is_empty() {
                let good = *watch.good_since.get_or_insert(now);
                if watch.bad_since.is_some() && !watch.reported {
                    // Too short to count.
                    *watch = Watch::default();
                } else if watch.reported && now - good >= limits.release {
                    let w = std::mem::take(watch);
                    closed.push((rule.id.clone(), w, good));
                }
                continue;
            }
            watch.good_since = None;
            if watch.bad_since.is_none() {
                watch.bad_since = Some(now);
                watch.scene = scene.clone();
            }
            for m in failed {
                match watch.worst.iter_mut().find(|w| w.metric == m.metric) {
                    Some(w) if w.excess < m.excess => *w = m,
                    Some(_) => {}
                    None => watch.worst.push(m),
                }
            }
            if !watch.reported && now - watch.bad_since.unwrap_or(now) >= limits.onset {
                watch.reported = true;
                events.push(LedgerEvent::Warning {
                    rule: rule.id.clone(),
                    text: summary(&rule.title, &watch.worst, None),
                });
            }
        }
        for (id, w, end) in closed {
            events.push(self.close(&id, w, end));
        }
        events
    }

    /// Files every continuous violation still open.
    pub fn flush(&mut self, now: f64) -> Vec<LedgerEvent> {
        std::mem::take(&mut self.watches)
            .into_iter()
            .filter(|(_, w)| w.reported)
            .map(|(id, w)| {
                let end = w.good_since.unwrap_or(now);
                self.close(&id, w, end)
            })
            .collect()
    }

    fn close(&mut self, id: &str, watch: Watch, end: f64) -> LedgerEvent {
        let rule = self.book.get(id).expect("watched rules exist");
        let mut f = finding(rule, watch.worst, &watch.scene);
        f.start = watch.bad_since.unwrap_or(end);
        f.end = end;
        let c = self.coverage.entry(id.into()).or_default();
        c.checks += 1;
        LedgerEvent::Filed(self.file(f))
    }

    fn file(&mut self, mut f: Finding) -> usize {
        f.evidence = self
            .samples
            .iter()
            .filter(|s| s.time >= f.start - 10.0)
            .copied()
            .collect();
        let index = self.findings.len();
        if f.counts() {
            for (i, old) in self.findings.iter_mut().enumerate().rev() {
                let related = old.rule != f.rule
                    && old.counts()
                    && f.start <= old.end + SAME_CAUSE_WINDOW
                    && old.start <= f.end + SAME_CAUSE_WINDOW
                    && CAUSES
                        .iter()
                        .any(|g| g.contains(&old.rule.as_str()) && g.contains(&f.rule.as_str()));
                if related {
                    if f.severity > old.severity {
                        old.absorbed_by = Some(index);
                    } else {
                        f.absorbed_by = Some(i);
                        break;
                    }
                }
            }
        }
        self.findings.push(f);
        index
    }

    pub fn commend(&mut self, scene: &Scene, title: &str, detail: impl Into<String>) {
        self.commendations.push(Commendation {
            time: scene.time,
            place: scene.place.clone(),
            trip: scene.trip,
            title: title.into(),
            detail: detail.into(),
        });
    }
}

fn tally(
    coverage: &mut BTreeMap<String, Coverage>,
    rule: &Rule,
    ok: bool,
    passed: u32,
    unknown: &[&str],
) {
    if ok && passed == 0 && unknown.is_empty() {
        return;
    }
    let c = coverage.entry(rule.id.clone()).or_default();
    if !ok || passed > 0 {
        c.checks += 1;
        c.complied += u32::from(ok);
    }
    note_unknown(c, unknown);
}

fn note_unknown(c: &mut Coverage, unknown: &[&str]) {
    for u in unknown {
        if !c.unknown.iter().any(|k| k == u) {
            c.unknown.push((*u).into());
        }
    }
}

fn finding(rule: &Rule, measured: Vec<Measurement>, scene: &Scene) -> Finding {
    let mut notes = vec![rule.basis_note().to_string(), rule.penalty_note().into()];
    notes.extend(tolerance(&rule.id).note(&measured[0].unit));
    Finding {
        rule: rule.id.clone(),
        title: rule.title.clone(),
        category: rule.category,
        start: scene.time,
        end: scene.time,
        place: scene.place.clone(),
        trip: scene.trip,
        measured,
        context: None,
        severity: rule.severity,
        severity_stated: rule.severity_stated,
        basis: rule.basis,
        confidence: rule.confidence,
        explanation: rule.explanation.clone(),
        notes,
        excused: None,
        absorbed_by: None,
        evidence: Vec::new(),
    }
}
