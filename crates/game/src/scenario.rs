//! Good first trips.

use anyhow::{Context, Result, anyhow};
use jiff::civil::{Date, Weekday};
use rtd_core::time::ServiceTime;

use crate::data::Catalog;
use crate::headless::WorkArgs;
use crate::job::{Begin, Job};
use crate::training::lessons::{Craft, Place, Site};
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
        when: "Route NB1 on a Saturday morning, up the canyon to Nederland and Eldora",
        story: "A full bus of skiers, with their skis in the bays below.  The road climbs half a \
                mile between rock walls, and the snow is fresh: slow down before each curve, \
                and stay off the brakes until you are through.",
        route: "NB1",
        headsign: Some("eldora"),
        time: ServiceTime(7 * 3600),
        weather: Choice::Snow,
        day: saturday,
    },
    Scenario {
        name: "Bags for the airport",
        when: "Route AB1 on a weekday morning, from Boulder to Denver Airport",
        story: "Nearly everyone has a suitcase and a flight to catch.  Load the bags, stay on \
                time, and drive smoothly: riders notice, and some of them tip.",
        route: "AB1",
        headsign: Some("airport"),
        time: ServiceTime(7 * 3600 + 1800),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Colfax at rush hour",
        when: "Route 15 on a weekday at 5 pm",
        story: "The busiest route in Denver.  There are people at almost every stop, the bus fills \
                up fast, and the schedule is tight.",
        route: "15",
        headsign: None,
        time: ServiceTime(17 * 3600),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Train to the plane",
        when: "A Line on a weekday morning, from Union Station",
        story: "Twenty-three miles at up to 79 mph.  Find out how early you have to brake to stop \
                a train where the doors belong.",
        route: "A",
        headsign: Some("airport"),
        time: ServiceTime(8 * 3600),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Groceries for the neighbors",
        when: "SeniorShopper on a weekday morning, to the store and home again",
        story: "Neighbors from senior apartments ride to the store together, and you take the \
                same people home with their groceries.  Many use a walker or a cane: kneel the \
                bus, and wait until everyone is seated.",
        route: "Shopper",
        headsign: None,
        time: ServiceTime(9 * 3600),
        weather: Choice::Climate,
        day: weekday,
    },
    Scenario {
        name: "Last bus",
        when: "Route 0 along Broadway, late at night",
        story: "Dark streets, a quiet bus, and a few riders who can't afford to miss the last \
                one.",
        route: "0",
        headsign: None,
        time: ServiceTime(23 * 3600 + 1800),
        weather: Choice::Climate,
        day: any,
    },
];

/// A quiet trip for the training.
const TRAINING: Scenario = Scenario {
    name: "Learn to Drive",
    when: "",
    story: "",
    route: "24",
    headsign: None,
    time: ServiceTime(10 * 3600),
    weather: Choice::Clear,
    day: weekday,
};

/// Work for a lesson, in practice or on the road.
pub fn training(catalog: &Catalog, today: Date, craft: Craft, place: Place) -> Result<Job> {
    let vehicle = Some(craft.vehicle().0);
    match place {
        Place::Lot | Place::Street => {
            let job = TRAINING.work(catalog, today, vehicle)?;
            let lot = matches!(place, Place::Lot);
            Ok(Job {
                begin: if lot { Begin::Lot } else { job.begin },
                ..job
            })
        }
        Place::Track(site) => Ok(Job {
            begin: Begin::Lot,
            ..on_line(catalog, today, vehicle, site)?
        }),
        Place::Line(site) => on_line(catalog, today, vehicle, site),
    }
}

/// A trip which begins at the site's station, or passes there.
fn on_line(catalog: &Catalog, today: Date, vehicle: Option<&str>, site: &Site) -> Result<Job> {
    /// Seconds between two tries, since some trips cover only a part of the
    /// line.
    const EVERY: i32 = 600;
    let first = Scenario {
        route: site.route,
        headsign: Some(site.headsign),
        ..TRAINING
    };
    let net = &catalog.schedule.net;
    let from = |job: Job| {
        let day = catalog.schedule.day(job.date);
        let v = day.vehicle(day.find(job.block, job.block_date)?);
        let pattern = &net.patterns[net.trips[v.trips[job.trip].ix()].pattern.ix()];
        let mut names = pattern.stops.iter().map(|s| &net.stops[s.stop.ix()].name);
        let stop = names.position(|n| n.contains(site.station))?;
        pattern
            .headsign
            .contains(site.headsign)
            .then_some(Job { stop, ..job })
    };
    (0..9)
        .filter_map(|i| {
            let time = ServiceTime(first.time.0 + i * EVERY);
            let work = Scenario { time, ..first }.work(catalog, today, vehicle);
            from(work.ok()?)
        })
        .next()
        .with_context(|| format!("no trip on the {} Line for the lesson", site.route))
}

impl Scenario {
    pub fn job(&self, catalog: &Catalog, today: Date) -> Result<Job> {
        self.work(catalog, today, None)
    }

    fn work(&self, catalog: &Catalog, today: Date, vehicle: Option<&str>) -> Result<Job> {
        let ends = catalog.schedule.dates();
        let dates = (0..14)
            .filter_map(|i| today.checked_add(jiff::Span::new().days(i)).ok())
            .filter(|d| (self.day)(d.weekday()))
            .map(|d| ends.map_or(d, |(a, b)| d.clamp(a, b)));
        let work = |date: Date, headsign: Option<&str>| WorkArgs {
            route: self.route.into(),
            date: Some(date),
            time: self.time,
            trip: None,
            headsign: headsign.map(Into::into),
            vehicle: vehicle.map(Into::into),
            livery: None,
            number: Vec::new(),
            weather: self.weather,
            report: false,
            seed: None,
            mobility_aids: 1.0,
        };
        let mut job = Err(anyhow!("no day for {}", self.name));
        // The route may rest on a holiday.
        for date in dates {
            job = work(date, self.headsign)
                .job(catalog)
                .or_else(|_| work(date, None).job(catalog));
            if job.is_ok() {
                break;
            }
        }
        job
    }
}
