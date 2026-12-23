//! Suggested drives.

use anyhow::Result;
use jiff::civil::{Date, Weekday};
use rtd_core::time::ServiceTime;
use rtd_schedule::SpecIx;

use crate::data::Catalog;
use crate::headless::WorkArgs;
use crate::job::{Begin, Job};
use crate::weather::Choice;

pub struct Scenario {
    pub name: &'static str,
    pub when: &'static str,
    pub story: &'static str,
    route: &'static str,
    headsign: Option<&'static str>,
    time: ServiceTime,
    weather: Choice,
    /// The next such day in the schedule, starting today.
    day: fn(Weekday) -> bool,
}

fn saturday(d: Weekday) -> bool {
    d == Weekday::Saturday
}

fn weekday(d: Weekday) -> bool {
    !matches!(d, Weekday::Saturday | Weekday::Sunday)
}

fn any(_: Weekday) -> bool {
    true
}

pub const ALL: &[Scenario] = &[
    Scenario {
        name: "Boulder Canyon in the snow",
        when: "Route NB1, Saturday morning, up the canyon to Nederland and Eldora",
        story: "Skiers fill the bus, and their skis ride in the bays below.  The road climbs \
                half a mile between rock walls, with fresh snow under the tires: slow down \
                before every curve, and leave the brakes alone in the middle of one.",
        route: "NB1",
        headsign: Some("eldora"),
        time: ServiceTime(7 * 3600),
        weather: Choice::Snow,
        day: saturday,
    },
    Scenario {
        name: "Bags for the airport",
        when: "Route AB1, a weekday morning from Boulder to Denver Airport",
        story: "Nearly everyone has a flight and a suitcase.  Load the bays without falling \
                behind schedule, and set the coach down gently: customers notice, and some of \
                them tip.",
        route: "AB1",
        headsign: Some("airport"),
        time: ServiceTime(7 * 3600 + 1800),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Colfax at rush hour",
        when: "Route 15, a weekday at five in the afternoon",
        story: "The busiest street in the system.  Someone waits at almost every stop, the bus \
                fills up, and the schedule never forgives.",
        route: "15",
        headsign: None,
        time: ServiceTime(17 * 3600),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Train to the plane",
        when: "A Line, a weekday morning from Union Station",
        story: "Twenty-three miles at up to 79 mph.  Learn how early a commuter train must \
                brake to stop at the mark.",
        route: "A",
        headsign: Some("airport"),
        time: ServiceTime(8 * 3600),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Last bus",
        when: "Route 0, late on a weeknight along Broadway",
        story: "Few customers, long shadows, and people who cannot miss this one.",
        route: "0",
        headsign: None,
        time: ServiceTime(23 * 3600 + 1800),
        weather: Choice::Climate,
        day: any,
    },
];

/// A quiet trip for the training.
const TRAINING: Scenario = Scenario {
    name: "Learn to drive",
    when: "",
    story: "",
    route: "24",
    headsign: None,
    time: ServiceTime(10 * 3600),
    weather: Choice::Clear,
    day: weekday,
};

/// Work for a lesson, in the lot or on the road, with a 40-foot bus.
pub fn training(catalog: &Catalog, today: Date, lot: bool) -> Result<Job> {
    let specs = &catalog.schedule.curated.specs;
    let spec = specs.iter().position(|s| s.id == "gillig-lf40-6300");
    let job = TRAINING.job(catalog, today)?;
    Ok(Job {
        begin: if lot { Begin::Lot } else { job.begin },
        spec: spec.map(|i| SpecIx(i as u16)),
        ..job
    })
}

impl Scenario {
    pub fn job(&self, catalog: &Catalog, today: Date) -> Result<Job> {
        let date = (0..14)
            .filter_map(|i| today.checked_add(jiff::Span::new().days(i)).ok())
            .find(|d| (self.day)(d.weekday()))
            .unwrap_or(today);
        let date = catalog
            .schedule
            .dates()
            .map_or(date, |(a, b)| date.clamp(a, b));
        let work = |headsign: Option<&str>| WorkArgs {
            route: self.route.into(),
            date: Some(date),
            time: self.time,
            trip: None,
            headsign: headsign.map(Into::into),
            vehicle: None,
            livery: None,
            weather: self.weather,
            report: false,
            seed: None,
        };
        work(self.headsign)
            .job(catalog)
            .or_else(|_| work(None).job(catalog))
    }
}
