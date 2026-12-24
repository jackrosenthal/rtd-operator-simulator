//! Opening hours.

use std::sync::OnceLock;

use rtd_core::assets;
use serde::Deserialize;

use crate::landmarks::show::Program;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Span {
    program: Program,
    from: String,
    to: String,
    #[serde(default)]
    days: Vec<u32>,
    hours: [f32; 2],
    /// Earlier opening on Saturdays.
    saturday: Option<f32>,
    #[serde(rename = "confidence")]
    _confidence: String,
    #[serde(rename = "source")]
    _source: String,
}

#[derive(Deserialize)]
struct Calendar {
    span: Vec<Span>,
}

/// What Elitch Gardens offers at an hour of a day.  `weekday` counts from 1
/// on Monday.
pub fn program(month: u32, day: u32, weekday: u32, hour: f32) -> Option<Program> {
    static CALENDAR: OnceLock<Calendar> = OnceLock::new();
    let c = CALENDAR
        .get_or_init(|| assets::load("landmarks/elitch/calendar.toml").expect("a calendar"));
    let today = format!("{month:02}-{day:02}");
    let span = c.span.iter().find(|s| {
        (&s.from..=&s.to).contains(&&today) && (s.days.is_empty() || s.days.contains(&weekday))
    })?;
    let open = span.saturday.filter(|_| weekday == 6);
    let open = open.unwrap_or(span.hours[0]);
    (open..span.hours[1])
        .contains(&hour)
        .then_some(span.program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_on_the_posted_evenings() {
        let holidays = Some(Program::Holidays);
        // Saturday, December 26, 2026, opens an hour early.
        assert_eq!(program(12, 26, 6, 16.5), holidays);
        assert_eq!(program(12, 27, 7, 16.5), None);
        assert_eq!(program(12, 27, 7, 18.0), holidays);
        assert_eq!(program(12, 25, 5, 18.0), None);
        assert_eq!(program(5, 6, 3, 12.0), None);
        assert_eq!(program(7, 8, 3, 12.0), Some(Program::Summer));
    }
}
