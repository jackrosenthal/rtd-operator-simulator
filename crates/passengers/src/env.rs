use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Conditions outside, and what kind of day riders are having.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Environment {
    /// 0 is Monday.
    pub weekday: u8,
    /// Degrees Celsius.
    pub temperature: f32,
    /// Meters per second.
    pub wind: f32,
    /// Rain, or melted snow, in millimeters per hour.
    pub precipitation: f32,
    pub snowing: bool,
    /// New snow over the last day, in centimeters.
    pub fresh_snow: f32,
    pub dark: bool,
    pub school_day: bool,
    /// The crowd event which draws riders to one venue.
    pub event: Option<SpecialEvent>,
    /// Ids of `[[event]]` tables in `route_character.toml` that are under way,
    /// e.g., `ski-day`.  `school_day` and `snowing` stand for
    /// `school-in-session` and `snow`.
    pub occasions: Vec<String>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            weekday: 1,
            temperature: 18.0,
            wind: 2.0,
            precipitation: 0.0,
            snowing: false,
            fresh_snow: 0.0,
            dark: false,
            school_day: true,
            event: None,
            occasions: Vec::new(),
        }
    }
}

impl Environment {
    /// Temperature as it feels to somebody standing in the wind.
    pub fn feels_like(&self) -> f32 {
        self.temperature
            - if self.temperature < 10.0 {
                0.9 * self.wind.min(12.0)
            } else {
                0.0
            }
    }

    /// Snow or ice covers the road.
    pub fn slick(&self) -> bool {
        self.temperature < 2.0 && (self.snowing || self.fresh_snow > 3.0)
    }

    /// Fills `school_day` and the seasonal occasions, e.g., Eldora's season,
    /// from the calendar.  Games and concerts are left to the host.
    pub fn set_season(&mut self, month: u8, day: u8) {
        let date = u16::from(month) * 100 + u16::from(day);
        let mut on = |id: &str, yes: bool| {
            self.occasions.retain(|o| o != id);
            if yes {
                self.occasions.push(id.to_owned());
            }
        };
        on("ski-day", !(416..1121).contains(&date));
        on(
            "holiday-travel",
            date >= 1218
                || date <= 103
                || (1122..1201).contains(&date)
                || (308..331).contains(&date),
        );
        on(
            "cu-in-session",
            (112..507).contains(&date) || (824..1218).contains(&date),
        );
        self.school_day = (106..603).contains(&date) || (816..1220).contains(&date);
    }

    pub fn is_on(&self, occasion: &str) -> bool {
        match occasion {
            "school-in-session" => self.school_day && !self.weekend(),
            "snow" => self.snowing,
            _ => self.occasions.iter().any(|o| o == occasion),
        }
    }

    /// Whether the occasion is on, and the share of counted days which had one.
    /// `None` when the occasion never falls on this kind of day.
    pub(crate) fn occasion(&self, id: &str) -> Option<(bool, f32)> {
        let usual = match id {
            "school-in-session" | "cu-in-session" if self.weekend() => return None,
            "school-in-session" => 0.92,
            "cu-in-session" => 0.8,
            "ski-day" => 0.35,
            "ball-arena" => 0.3,
            "holiday-travel" => 0.15,
            "rockies-game" => 0.12,
            _ => 0.05,
        };
        Some((self.is_on(id), usual))
    }

    pub fn weekend(&self) -> bool {
        self.weekday >= 5
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpecialEvent {
    /// As riders would say it, e.g., `the Rockies game`.
    pub name: String,
    pub sports: bool,
    pub venue: DVec2,
    /// Seconds since the service day began.
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub seed: u64,
    pub rates: Rates,
    /// A courteous operator answers, secures, and announces without the host
    /// sending `OperatorAction`s.  For autopilot, and for vehicles that nobody
    /// drives.
    pub automatic_operator: bool,
    /// The automatic operator prints tickets.  Off when the host works the
    /// printer.
    pub automatic_tickets: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 1,
            rates: Rates::default(),
            automatic_operator: false,
            automatic_tickets: true,
        }
    }
}

/// Multipliers of realistic frequencies; 1.0 everywhere is the best estimate
/// in `docs/research/passengers.md`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rates {
    pub demand: f32,
    /// Day-to-day spread around average demand; 0 repeats the averages.
    pub variation: f32,
    /// Also service animals, and strollers which have to stay open.
    pub mobility_aids: f32,
    pub bikes: f32,
    /// Medical emergencies, crises, intoxication, and arguments.
    pub incidents: f32,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            demand: 1.0,
            variation: 1.0,
            mobility_aids: 1.0,
            bikes: 1.0,
            incidents: 1.0,
        }
    }
}
