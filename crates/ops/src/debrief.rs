//! The evaluation after a shift.

use std::collections::BTreeMap;
use std::fmt;

use rtd_core::time::ServiceTime;
use serde::{Deserialize, Serialize};

use crate::Operations;
use crate::career::{Career, Charge, ShiftRecord, Standing, standing};
use crate::findings::Commendation;
use crate::incidents::Incident;
use crate::operations::{customers, describe_deviation, dollars, duration};
use crate::output::{Notice, NoticeKind};
use crate::plan::ServiceClass;
use crate::rules::Severity;
use crate::storm::Delays;

/// Counts for one trip.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TripTally {
    pub finished: bool,
    pub skipped: bool,
    pub short_turned: bool,
    /// Timepoint departures, as RTD counts them.
    pub early: u32,
    pub on_time: u32,
    pub late: u32,
    pub worst_deviation: f64,
    pub arrival_deviation: f64,
    pub served: u32,
    pub passed: u32,
    /// Customers left at stops the vehicle passed.
    pub passed_up: u32,
    pub boarded: u32,
    pub falls: u32,
    pub miles: f64,
    /// Meters, at stops with a clear curb.
    pub curb_gaps: Vec<f32>,
    /// Late departures which bags, snow, or a hold caused.
    pub late_with_cause: u32,
    /// Lateness on arrival at the last stop, by cause.
    pub delays: Delays,
    pub bags_loaded: u32,
    pub bags_returned: u32,
    /// Seconds spent at the bays.
    pub baggage_time: f64,
    pub tickets: TicketTally,
    /// Cents.  Tips never affect the score.
    pub tips: Vec<u32>,
    /// On the trip's mountain road.
    pub snow_miles: f64,
}

/// Tickets of the bus printer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketTally {
    pub requested: u32,
    pub declined: u32,
    pub taken: u32,
    /// Canceled, returned, or never taken.
    pub voided: u32,
    /// Customers who paid, waited, and rode on without a ticket.
    pub forgotten: u32,
}

impl TripTally {
    pub fn departures(&self) -> u32 {
        self.early + self.on_time + self.late
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TripReport {
    pub route: String,
    pub headsign: String,
    pub start: ServiceTime,
    pub tally: TripTally,
    /// Of RTD's timepoint departures in September 2026, for comparison.
    pub benchmark: f64,
    /// Hard starts, stops, and turns.
    pub rough: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Debrief {
    pub record: ShiftRecord,
    pub trips: Vec<TripReport>,
    /// Coaching without points, by rule.
    pub advice: Vec<Charge>,
    pub commendations: Vec<Commendation>,
    /// Text, and whether the comment is favorable.
    pub comments: Vec<(String, bool)>,
    /// Defects which the pre-trip caught, and which the pre-trip missed.
    pub defects_caught: Vec<String>,
    pub defects_missed: Vec<String>,
    /// Points over the rolling window, including this shift.
    pub points: u32,
    pub standing: Standing,
    pub narrative: Vec<String>,
    /// Rules which applied, and which the game could not measure.
    pub unmeasured: Vec<String>,
}

impl Operations {
    /// Evaluates the shift so far.  `career` holds the earlier shifts.
    pub fn debrief(&self, career: &Career) -> Debrief {
        let book = &self.ledger.book;
        let date = self.setup.date;
        let mut by_rule: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, f) in self.ledger.findings.iter().enumerate() {
            if f.counts() {
                by_rule.entry(&f.rule).or_default().push(i);
            }
        }
        let (mut charges, mut advice) = (Vec::new(), Vec::new());
        for (rule, list) in by_rule {
            let worst = list
                .iter()
                .map(|&i| &self.ledger.findings[i])
                .max_by_key(|f| f.severity)
                .expect("each group has a finding");
            let repeat = book.discipline.repeat_escalates
                && worst.severity > Severity::Advice
                && career.repeats(rule, date, &book.discipline);
            let severity = if repeat {
                worst.severity.escalated()
            } else {
                worst.severity
            };
            let charge = Charge {
                rule: rule.into(),
                title: worst.title.clone(),
                times: list.len() as u32,
                severity,
                points: book.points(severity, worst.category),
                severity_stated: worst.severity_stated,
                repeat,
            };
            if severity == Severity::Advice {
                advice.push(charge);
            } else {
                charges.push(charge);
            }
        }
        charges.sort_by_key(|c| std::cmp::Reverse((c.severity, c.times)));
        advice.sort_by_key(|c| std::cmp::Reverse(c.times));

        let trips: Vec<TripReport> = self
            .tallies
            .iter()
            .map(|(&i, tally)| {
                let plan = self.trip_plan(i);
                let rough = self
                    .ledger
                    .findings
                    .iter()
                    .filter(|f| f.trip == Some(i) && f.rule.starts_with("smooth-") && f.counts())
                    .count();
                TripReport {
                    route: plan.route.clone(),
                    headsign: plan.headsign.clone(),
                    start: plan.start(),
                    tally: tally.clone(),
                    benchmark: match plan.class {
                        ServiceClass::Local => book.on_time.benchmark.local,
                        ServiceClass::Regional => book.on_time.benchmark.regional,
                        _ => book.on_time.benchmark.all,
                    },
                    rough: rough as u32,
                }
            })
            .collect();

        let mut routes: Vec<String> = Vec::new();
        for t in &trips {
            if !routes.contains(&t.route) {
                routes.push(t.route.clone());
            }
        }
        let start = self.log.first().map_or(self.time(), |n| n.time);
        let record = ShiftRecord {
            date,
            run: self.setup.assignment.run.clone(),
            vehicle: self.piece().vehicle.number.clone(),
            routes,
            trips: trips.iter().filter(|t| t.tally.finished).count() as u32,
            hours: ((self.time() - start) / 36.0).round() / 100.0,
            departures: trips.iter().map(|t| t.tally.departures()).sum(),
            on_time: trips.iter().map(|t| t.tally.on_time).sum(),
            complaints: self.comments.iter().filter(|c| !c.2).count() as u32,
            commendations: self.comments.iter().filter(|c| c.2).count() as u32,
            charges,
        };
        let points = career.points(date, &book.discipline)
            + record.charges.iter().map(|c| c.points).sum::<u32>();
        let left_yard = self
            .log
            .iter()
            .any(|n| n.kind == NoticeKind::Phase(crate::output::Phase::PullOut));
        Debrief {
            points,
            standing: standing(points, &book.discipline),
            trips,
            advice,
            commendations: self.ledger.commendations.clone(),
            comments: self
                .comments
                .iter()
                .map(|(_, text, good)| (text.clone(), *good))
                .collect(),
            defects_caught: self
                .inspection
                .caught()
                .into_iter()
                .map(|(_, text)| text.into())
                .collect(),
            defects_missed: if left_yard {
                self.inspection
                    .missed_defects()
                    .into_iter()
                    .map(Into::into)
                    .collect()
            } else {
                Vec::new()
            },
            narrative: self.narrative(),
            unmeasured: self
                .ledger
                .coverage
                .iter()
                .filter(|(_, c)| c.checks == 0 && !c.unknown.is_empty())
                .filter_map(|(id, _)| book.get(id).map(|r| r.title.clone()))
                .collect(),
            record,
        }
    }

    /// One line per event worth retelling.  Routine stops are left out.
    fn narrative(&self) -> Vec<String> {
        let tell = |n: &Notice| match &n.kind {
            NoticeKind::Departed {
                trip,
                stop,
                deviation,
            } => {
                let s = &self.trip_plan(*trip).stops[*stop];
                *stop == 0 || s.timepoint && !(-60.0..=300.0).contains(deviation)
            }
            NoticeKind::Arrived { trip, stop } => *stop + 1 == self.trip_plan(*trip).stops.len(),
            // The collision has a line of its own.
            NoticeKind::Violation(i) => {
                let f = &self.ledger.findings[*i];
                f.counts() && f.rule != "preventable-collision"
            }
            NoticeKind::Passed { .. }
            | NoticeKind::Coaching(_)
            | NoticeKind::Warning { .. }
            | NoticeKind::Incident(Incident::Road { .. })
            | NoticeKind::Refused => false,
            _ => true,
        };
        self.log
            .iter()
            .filter(|n| tell(n))
            .map(|n| format!("{}  {}", clock(n.time), n.text))
            .collect()
    }
}

fn clock(time: f64) -> String {
    ServiceTime(time.floor() as i32).to_string()
}

fn percent(part: u32, whole: u32) -> f64 {
    100.0 * f64::from(part) / f64::from(whole.max(1))
}

fn times(n: u32) -> String {
    if n == 1 {
        String::new()
    } else {
        format!(", {n} times")
    }
}

impl fmt::Display for Debrief {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = &self.record;
        writeln!(
            f,
            "Run {}, vehicle {}, {}: {:.1} hours",
            r.run, r.vehicle, r.date, r.hours
        )?;
        for t in &self.trips {
            let y = &t.tally;
            writeln!(f, "\nRoute {} to {}, {}", t.route, t.headsign, t.start)?;
            if y.departures() > 0 {
                writeln!(
                    f,
                    "  On time at {} of {} timepoints ({:.0}%; RTD averaged {:.0}%)",
                    y.on_time,
                    y.departures(),
                    percent(y.on_time, y.departures()),
                    100.0 * t.benchmark
                )?;
                if y.early + y.late > 0 {
                    writeln!(
                        f,
                        "  {} more than 1 minute early, and {} more than 5 minutes late",
                        y.early, y.late
                    )?;
                }
                if y.late_with_cause > 0 {
                    writeln!(
                        f,
                        "  {} of the late departures had a cause beyond the operator",
                        y.late_with_cause
                    )?;
                }
            }
            if y.finished {
                writeln!(
                    f,
                    "  Reached the last stop {}",
                    describe_deviation(y.arrival_deviation)
                )?;
                let causes = y.delays.describe();
                if !causes.is_empty() {
                    writeln!(f, "  Delay by cause: {causes}")?;
                }
            }
            writeln!(f, "  {} stops served, and {} boarded", y.served, y.boarded)?;
            if y.passed_up > 0 {
                writeln!(f, "  {} left at stops the vehicle passed", y.passed_up)?;
            }
            if y.bags_loaded + y.bags_returned > 0 {
                writeln!(
                    f,
                    "  {} bags loaded, and {} returned, in {}",
                    y.bags_loaded,
                    y.bags_returned,
                    duration(y.baggage_time)
                )?;
            }
            let k = y.tickets;
            if k != TicketTally::default() {
                write!(f, "  {} transfers taken", k.taken)?;
                for (n, what) in [(k.voided, "wasted"), (k.forgotten, "forgotten")] {
                    if n > 0 {
                        write!(f, ", {n} {what}")?;
                    }
                }
                writeln!(f)?;
            }
            if y.snow_miles >= 0.1 {
                writeln!(f, "  {:.1} snowy miles on the mountain road", y.snow_miles)?;
            }
            if !y.curb_gaps.is_empty() {
                let mean = y.curb_gaps.iter().sum::<f32>() / y.curb_gaps.len() as f32;
                writeln!(f, "  Average curb gap {:.0} inches", mean / 0.0254)?;
            }
            writeln!(f, "  Rough starts, stops, and turns: {}", t.rough)?;
        }
        if !self.commendations.is_empty() {
            writeln!(f, "\nDone well")?;
            for c in &self.commendations {
                writeln!(f, "  {}  {}.  {}", clock(c.time), c.title, c.detail)?;
            }
        }
        if !r.charges.is_empty() {
            writeln!(f, "\nViolations, as if a supervisor saw every one")?;
            for c in &r.charges {
                writeln!(
                    f,
                    "  {}{}: {}, {} points{}{}",
                    c.title,
                    times(c.times),
                    c.severity.label(),
                    c.points,
                    if c.repeat {
                        ", raised one class for a repeat within 12 months"
                    } else {
                        ""
                    },
                    if c.severity_stated {
                        ""
                    } else {
                        " (RTD publishes no class for this rule, so the game assumes one)"
                    }
                )?;
            }
        }
        if !self.advice.is_empty() {
            writeln!(f, "\nCoaching, without points")?;
            for c in &self.advice {
                writeln!(f, "  {}{}", c.title, times(c.times))?;
            }
        }
        for (title, list) in [
            ("Defects the pre-trip caught", &self.defects_caught),
            ("Defects the pre-trip missed", &self.defects_missed),
        ] {
            if !list.is_empty() {
                writeln!(f, "\n{title}")?;
                for d in list {
                    writeln!(f, "  {d}")?;
                }
            }
        }
        if !self.comments.is_empty() {
            writeln!(f, "\nCustomer comments")?;
            for (text, good) in &self.comments {
                writeln!(f, "  {} \"{text}\"", if *good { "+" } else { "-" })?;
            }
        }
        let tips: Vec<u32> = self
            .trips
            .iter()
            .flat_map(|t| t.tally.tips.clone())
            .collect();
        if !tips.is_empty() {
            writeln!(
                f,
                "\nTips: {} from {}",
                dollars(tips.iter().sum()),
                customers(tips.len() as u32)
            )?;
        }
        writeln!(f, "\nPoints over 12 months: {}", self.points)?;
        match self.standing {
            Standing::Good => Ok(()),
            Standing::Jeopardy => writeln!(f, "Ten points put the job in jeopardy."),
            Standing::Termination => writeln!(f, "Eleven points may end employment."),
        }
    }
}
