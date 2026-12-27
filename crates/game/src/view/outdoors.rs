use std::sync::Arc;

use jiff::civil::Date;
use rtd_schedule::{Day, Schedule};
use rtd_traffic::{Traffic, Walker};
use rtd_world::World;

use crate::sim::leg::LegKind;
use crate::sim::yard::Yard;
use crate::sim::{Progress, Sim};
use crate::weather;

/// The city around a camera, with or without a player's vehicle.
#[derive(Clone, Copy)]
pub struct Outdoors<'a> {
    pub schedule: &'a Arc<Schedule>,
    pub day: &'a Day,
    pub date: Date,
    pub weather: &'a weather::Day,
    /// Seconds of the service day.
    pub time: f64,
    /// Seconds on the clock which pass in one second.
    pub pace: f64,
    /// Seconds for lamps which flash, whatever the pace.
    pub pulse: f64,
    pub world: Option<&'a World>,
    pub traffic: Option<&'a Traffic>,
    /// People on foot apart from those of the traffic.
    pub patrons: &'a [Walker],
    /// Fraction of the way from the last step of traffic to the next.
    pub tick: f64,
    pub own: Option<Progress>,
    pub home: Option<Home<'a>>,
}

/// The garage of the player's bus.
#[derive(Clone, Copy)]
pub struct Home<'a> {
    /// Of the bus.
    pub number: u32,
    /// `None` where no lane is the player's.
    pub yard: Option<&'a Yard>,
    /// Whether the shift has yet to leave the garage.
    pub leaving: bool,
}

impl<'a> Outdoors<'a> {
    /// The same place at another time.
    pub fn at(self, time: f64, tick: f64, traffic: Option<&'a Traffic>) -> Self {
        Self {
            time,
            pulse: time,
            tick,
            traffic,
            ..self
        }
    }

    pub fn of(sim: &'a Sim, f: f64) -> Self {
        Self {
            schedule: &sim.schedule,
            day: &sim.day,
            date: sim.job.date,
            weather: &sim.weather,
            time: sim.time,
            pace: 1.0,
            pulse: sim.time,
            world: sim.world.as_ref(),
            traffic: sim.street.as_ref().map(|s| &s.traffic),
            patrons: &[],
            tick: sim.tick_fraction(f),
            own: Some(sim.progress()),
            home: sim.numbers.first().map(|&number| Home {
                number,
                yard: sim.yard.as_ref(),
                leaving: matches!(sim.leg.kind, LegKind::PullOut),
            }),
        }
    }
}
