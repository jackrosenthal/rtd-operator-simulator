//! Weather for a date, drawn from Denver's climate.

use glam::Vec2;
use jiff::Timestamp;
use jiff::civil::Date;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use rtd_ops::storm::Storm;
use rtd_physics::RoadCondition;
use rtd_render::Weather as Sky;
use rtd_world::Conditions;
use serde::{Deserialize, Serialize};

/// NOAA monthly normals for 1991 to 2020: high and low in °F and days with
/// 0.01 in of precipitation at Denver International Airport (USW00003017),
/// and days with 0.1 in of snowfall and days with 1 in of snow on the ground
/// at Central Park (USW00023062).
const NORMALS: [[f32; 5]; 12] = [
    [44.6, 18.7, 4.4, 5.0, 10.0],
    [45.7, 19.7, 5.5, 5.3, 9.3],
    [55.7, 27.5, 6.2, 4.8, 3.9],
    [61.7, 33.9, 9.0, 4.1, 2.0],
    [71.2, 43.6, 10.4, 0.8, 0.2],
    [83.4, 53.0, 8.1, 0.0, 0.0],
    [89.9, 60.2, 8.3, 0.0, 0.0],
    [87.5, 58.3, 7.5, 0.0, 0.0],
    [79.6, 50.0, 6.0, 0.4, 0.2],
    [65.3, 37.0, 5.3, 1.8, 1.5],
    [52.9, 26.0, 4.6, 4.6, 5.4],
    [44.0, 18.4, 4.4, 4.6, 10.0],
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Choice {
    /// Typical of the date.
    #[default]
    Climate,
    Clear,
    Cloudy,
    Overcast,
    Fog,
    Rain,
    Thunderstorm,
    Snow,
    Blizzard,
    /// Sun after a storm, with snow on the ground.
    SnowOnGround,
}

impl Choice {
    pub const ALL: [(Choice, &str); 10] = [
        (Choice::Climate, "Typical for the date"),
        (Choice::Clear, "Clear"),
        (Choice::Cloudy, "Partly cloudy"),
        (Choice::Overcast, "Overcast"),
        (Choice::Fog, "Fog"),
        (Choice::Rain, "Rain"),
        (Choice::Thunderstorm, "Thunderstorm"),
        (Choice::Snow, "Snow"),
        (Choice::Blizzard, "Blizzard"),
        (Choice::SnowOnGround, "Snow on the ground"),
    ];
}

/// One day's weather.  Precipitation comes and goes in one spell.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub choice: Choice,
    /// Degrees Celsius.
    pub high: f32,
    pub low: f32,
    /// Seconds of the service day, when something falls.
    spell: Option<(f64, f64)>,
}

impl Day {
    pub fn new(choice: Choice, date: Date, seed: u64) -> Self {
        let day = date.year() as u64 * 366 + date.day_of_year() as u64;
        let mut rng = Pcg64::seed_from_u64(seed ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let month = date.month() as usize - 1;
        // Blend toward the neighboring month, since normals describe the
        // middle of a month.
        let lean = (f32::from(date.day()) - 15.5) / 30.0;
        let other = if lean < 0.0 { month + 11 } else { month + 1 } % 12;
        let n: [f32; 5] = std::array::from_fn(|i| {
            NORMALS[month][i] + (NORMALS[other][i] - NORMALS[month][i]) * lean.abs()
        });
        let [high, low, wet, snowy, covered] = n;
        let mut spread = || (rng.random::<f32>() + rng.random::<f32>() - 1.0) * 14.0;
        let shift = spread();
        let celsius = |f: f32| (f - 32.0) / 1.8;
        let mut out = Self {
            choice,
            high: celsius(high + shift),
            low: celsius(low + shift * 0.7),
            spell: None,
        };
        if choice == Choice::Climate {
            let roll: f32 = rng.random::<f32>() * 30.4;
            let sky: f32 = rng.random();
            out.choice = if roll < snowy {
                Choice::Snow
            } else if roll < wet.max(snowy) {
                if (4..=8).contains(&month) {
                    Choice::Thunderstorm
                } else {
                    Choice::Rain
                }
            } else if roll < wet.max(snowy) + covered {
                Choice::SnowOnGround
            } else if sky < 0.45 {
                Choice::Clear
            } else if sky < 0.82 {
                Choice::Cloudy
            } else {
                Choice::Overcast
            };
            // Summer storms build over the mountains, and arrive in the
            // afternoon.
            let start = match out.choice {
                Choice::Thunderstorm => 13.5 + 4.0 * rng.random::<f64>(),
                _ => 24.0 * rng.random::<f64>(),
            };
            let hours = match out.choice {
                Choice::Thunderstorm => 0.5 + 1.0 * rng.random::<f64>(),
                _ => 3.0 + 7.0 * rng.random::<f64>(),
            };
            out.spell = Some((start * 3600.0, (start + hours) * 3600.0));
        }
        match out.choice {
            Choice::Snow | Choice::Blizzard => {
                out.high = out.high.min(-1.0);
                out.low = out.low.min(-7.0);
            }
            Choice::SnowOnGround => out.high = out.high.min(4.0),
            Choice::Rain => out.low = out.low.max(2.0),
            _ => {}
        }
        out
    }

    /// 0 dry to 1 falling, easing over a quarter of an hour.
    fn falling(&self, time: f64) -> f32 {
        let Some((from, to)) = self.spell else {
            return 1.0;
        };
        let edge = 900.0;
        (((time - from) / edge).min((to - time) / edge)).clamp(0.0, 1.0) as f32
    }

    /// How far the clouds have closed, 0 to 1, over the quarter of an hour
    /// before something falls, and again after the end.
    fn gathering(&self, time: f64) -> f32 {
        let Some((from, to)) = self.spell else {
            return 1.0;
        };
        let away = (from - time).max(time - to).max(0.0);
        (1.0 - away / 900.0).max(0.0) as f32
    }

    /// How wet the first five minutes have left the streets, 0 to 1.
    fn soaked(&self, time: f64) -> f32 {
        self.spell
            .map_or(1.0, |s| ((time - s.0) / 300.0).clamp(0.0, 1.0) as f32)
    }

    /// Degrees Celsius, lowest before dawn and highest in mid-afternoon.
    pub fn temperature(&self, time: f64) -> f32 {
        let hour = time / 3600.0;
        let wave = ((hour - 15.5) / 24.0 * std::f64::consts::TAU).cos() as f32;
        self.low + (self.high - self.low) * (0.5 + 0.5 * wave)
    }

    pub fn sky(&self, time: f64) -> Sky {
        let f = self.falling(time);
        let after = self.spell.is_some_and(|s| time > s.0);
        let wind = Vec2::new(2.5, 1.0);
        match self.choice {
            Choice::Climate | Choice::Clear => Sky::clear(),
            Choice::Cloudy => Sky {
                clouds: 0.5,
                cirrus: 0.5,
                ..Sky::clear()
            },
            Choice::Overcast => Sky::overcast(),
            Choice::Fog => Sky {
                visibility: 250.0,
                wetness: 0.3,
                wind: Vec2::ZERO,
                ..Sky::overcast()
            },
            Choice::Rain | Choice::Thunderstorm if f > 0.0 => {
                let amount = if self.choice == Choice::Rain {
                    0.35
                } else {
                    0.85
                };
                let sky = Sky::raining(amount * f);
                Sky {
                    wetness: sky.wetness * self.soaked(time),
                    wind: wind * (1.0 + 2.0 * amount * f),
                    ..sky
                }
            }
            Choice::Rain | Choice::Thunderstorm => {
                let (dry, rain) = (Sky::clear(), Sky::raining(0.0));
                let near = self.gathering(time);
                Sky {
                    clouds: 0.6 + (rain.clouds - 0.6) * near,
                    visibility: dry.visibility * (rain.visibility / dry.visibility).powf(near),
                    wetness: if after {
                        0.4 + (rain.wetness - 0.4) * near
                    } else {
                        0.0
                    },
                    ..dry
                }
            }
            Choice::Snow if f > 0.0 => {
                let sky = Sky::snowing(0.35 * f);
                Sky {
                    wetness: sky.wetness * f,
                    ..sky
                }
            }
            Choice::Snow => Sky {
                snow_cover: if after { 0.8 } else { 0.0 },
                ..Sky::overcast()
            },
            Choice::Blizzard => Sky {
                wind: Vec2::new(-9.0, -10.0),
                ..Sky::snowing(1.0)
            },
            Choice::SnowOnGround => Sky {
                snow_cover: 0.7,
                wetness: 0.25,
                ..Sky::clear()
            },
        }
    }

    pub fn storm(&self) -> Option<Storm> {
        let severity = match self.choice {
            Choice::Snow => 0.45,
            Choice::Blizzard => 1.0,
            _ => return None,
        };
        Some(Storm { severity })
    }

    pub fn road(&self, time: f64) -> RoadCondition {
        let sky = self.sky(time);
        if sky.snow > 0.05 {
            RoadCondition::Snow
        } else if sky.wetness > 0.35 {
            if self.temperature(time) < -1.0 {
                RoadCondition::Ice
            } else {
                RoadCondition::Wet
            }
        } else {
            RoadCondition::Dry
        }
    }

    /// Hours since something began to fall, and hours since the end.
    fn since(&self, time: f64) -> (f32, f32) {
        let hours = |t: f64| ((time - t) / 3600.0).max(0.0) as f32;
        // A day-long storm began the evening before.
        self.spell
            .map_or((10.0, 0.0), |(from, to)| (hours(from), hours(to)))
    }

    /// What lies on the ground.
    pub fn conditions(&self, time: f64) -> Conditions {
        let temperature = self.temperature(time);
        let wet = self.sky(time).wetness;
        let (begun, over) = self.since(time);
        let falling = begun - over;
        // Plows keep up with main roads only after the storm.
        let storm = |rate: f32| Conditions {
            wet: 0.0,
            snow: rate * falling,
            plowed: (0.05 * falling).min(0.35) + (0.2 * over).min(0.55),
            sanded: (0.04 * falling).min(0.3) + (0.15 * over).min(0.3),
            temperature,
        };
        match self.choice {
            Choice::Snow => storm(0.008),
            Choice::Blizzard => storm(0.03),
            Choice::SnowOnGround => Conditions {
                wet: 0.1,
                snow: 0.05,
                plowed: 0.95,
                sanded: 0.5,
                temperature,
            },
            _ => Conditions {
                wet,
                temperature,
                ..Conditions::default()
            },
        }
    }

    pub fn describe(&self, time: f64) -> &'static str {
        let falling = self.falling(time) > 0.0;
        match self.choice {
            Choice::Climate | Choice::Clear => "Clear",
            Choice::Cloudy => "Partly cloudy",
            Choice::Overcast => "Overcast",
            Choice::Fog => "Fog",
            Choice::Rain if falling => "Rain",
            Choice::Thunderstorm if falling => "Thunderstorm",
            Choice::Rain | Choice::Thunderstorm => "Mostly cloudy",
            Choice::Snow if falling => "Snow",
            Choice::Snow => "Cloudy, snow today",
            Choice::Blizzard => "Blizzard",
            Choice::SnowOnGround => "Clear, snow on the ground",
        }
    }
}

/// Seconds since 1970 for a time on a service day's clock.
pub fn unix_time(date: Date, time: f64) -> f64 {
    // The service day starts 12 hours before noon, even when clocks change.
    date.at(12, 0, 0, 0)
        .in_tz("America/Denver")
        .map_or(0.0, |z| z.timestamp().as_second() as f64)
        - 43_200.0
        + time
}

/// Minute of the day on Denver's clocks, from minutes since 1970.
pub fn minute_of_day(minutes: i64) -> u32 {
    Timestamp::from_second(minutes * 60)
        .and_then(|t| t.in_tz("America/Denver"))
        .map_or(0, |z| z.hour() as u32 * 60 + z.minute() as u32)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn service_times_become_clock_times() {
        let shown = |day, time: f64| minute_of_day((unix_time(day, time * 3600.0) / 60.0) as i64);
        assert_eq!(shown(date(2026, 1, 15), 8.5), 8 * 60 + 30);
        assert_eq!(shown(date(2026, 7, 15), 8.5), 8 * 60 + 30);
        assert_eq!(shown(date(2026, 7, 15), 25.5), 90);
        // The night that clocks move ahead at 2.
        assert_eq!(shown(date(2026, 3, 7), 25.5), 90);
        assert_eq!(shown(date(2026, 3, 7), 26.5), 3 * 60 + 30);
        assert_eq!(shown(date(2026, 3, 8), 8.0), 8 * 60);
    }
}
