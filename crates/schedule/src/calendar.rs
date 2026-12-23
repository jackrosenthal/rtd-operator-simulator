use jiff::civil::{Date, Weekday};
use rtd_core::network::{Network, Service, ServiceIx};
use serde::Deserialize;

/// Schedule a date follows.  A holiday usually follows the Sunday schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DayType {
    Weekday,
    Saturday,
    Sunday,
}

impl DayType {
    /// The schedule a service belongs to, whichever dates the service runs on.
    pub fn of(service: &Service) -> Self {
        match service.weekdays {
            [.., false, false] => Self::Weekday,
            [.., true, false] => Self::Saturday,
            _ => Self::Sunday,
        }
    }
}

pub fn ymd(date: Date) -> u32 {
    (date.year() as u32) * 10_000 + (date.month() as u32) * 100 + date.day() as u32
}

pub fn from_ymd(ymd: u32) -> Option<Date> {
    Date::new(
        (ymd / 10_000) as i16,
        (ymd / 100 % 100) as i8,
        (ymd % 100) as i8,
    )
    .ok()
}

pub fn runs_on(service: &Service, date: Date) -> bool {
    let day = ymd(date);
    let weekday = date.weekday().to_monday_zero_offset() as usize;
    service.added.contains(&day)
        || (service.weekdays[weekday]
            && (service.start_date..=service.end_date).contains(&day)
            && !service.removed.contains(&day))
}

pub fn services_on(net: &Network, date: Date) -> Vec<ServiceIx> {
    (0..net.services.len() as u32)
        .map(ServiceIx)
        .filter(|s| runs_on(&net.services[s.ix()], date))
        .collect()
}

/// Classifies a date by the services which run, so a holiday reports the
/// schedule in effect.  `None` when no service runs.
pub fn day_type(net: &Network, date: Date) -> Option<DayType> {
    let on = services_on(net, date);
    let normally = |days: &[usize]| {
        on.iter()
            .any(|s| days.iter().any(|&d| net.services[s.ix()].weekdays[d]))
    };
    if normally(&[0, 1, 2, 3, 4]) {
        Some(DayType::Weekday)
    } else if normally(&[5]) {
        Some(DayType::Saturday)
    } else if normally(&[6]) {
        Some(DayType::Sunday)
    } else {
        None
    }
}

/// Whether the date follows another weekday's schedule.
pub fn is_holiday(net: &Network, date: Date) -> bool {
    let usual = match date.weekday() {
        Weekday::Saturday => DayType::Saturday,
        Weekday::Sunday => DayType::Sunday,
        _ => DayType::Weekday,
    };
    day_type(net, date).is_some_and(|d| d != usual)
}

/// Seconds from the start of `date`'s service day to the start of the next
/// one: 86400, except when clocks change.
pub fn service_day_length(date: Date) -> i32 {
    let noon = |d: Date| {
        d.at(12, 0, 0, 0)
            .in_tz("America/Denver")
            .ok()
            .map(|z| z.timestamp().as_second())
    };
    let next = date.tomorrow().ok().and_then(noon);
    match (noon(date), next) {
        (Some(a), Some(b)) => (b - a) as i32,
        _ => 86_400,
    }
}
