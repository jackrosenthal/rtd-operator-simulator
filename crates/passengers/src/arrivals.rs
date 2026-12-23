//! Draws how many riders come to each stop, when, and where they get off.

use rand::RngExt;
use rand_distr::{Distribution, Gamma, Poisson};
use rand_pcg::Pcg32;

use crate::character::{Band, RouteCharacter, SituationKind};
use crate::env::Environment;
use crate::person::Purpose;
use crate::trip::TripPlan;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Arrival {
    pub time: f64,
    pub stop: usize,
}

/// Coefficients of variation of a whole trip's demand, and of one stop's,
/// beyond the Poisson spread.
const TRIP_SPREAD: f32 = 0.22;
const STOP_SPREAD: f32 = 0.45;

/// Mean 1, with the given coefficient of variation.
fn spread(rng: &mut Pcg32, cv: f32) -> f32 {
    if cv <= 0.0 {
        return 1.0;
    }
    let shape = 1.0 / (cv * cv);
    Gamma::new(shape, cv * cv).map_or(1.0, |g| g.sample(rng))
}

fn whole(rng: &mut Pcg32, x: f32) -> usize {
    x as usize + usize::from(rng.random::<f32>() < x.fract())
}

/// Riders who board at each stop.
pub(crate) fn counts(rng: &mut Pcg32, plan: &TripPlan, demand: f32, variation: f32) -> Vec<usize> {
    let v = variation;
    let trip = demand * spread(rng, TRIP_SPREAD * v);
    plan.stops
        .iter()
        .map(|s| {
            let mean = s.boardings * trip * spread(rng, STOP_SPREAD * v);
            if v <= 0.0 || mean <= 0.0 {
                return whole(rng, mean);
            }
            Poisson::new(mean).map_or(0, |p| p.sample(rng) as usize)
        })
        .collect()
}

/// Every rider on board is equally likely to get off, at the rate that
/// reproduces the stop's average alightings.
pub(crate) fn destination(rng: &mut Pcg32, plan: &TripPlan, origin: usize) -> usize {
    let last = plan.stops.len() - 1;
    for j in origin + 1..last {
        let aboard = plan.stops[j - 1].load;
        if plan.stops[j].drop_off
            && aboard > 0.0
            && rng.random::<f32>() < plan.stops[j].alightings / aboard
        {
            return j;
        }
    }
    last
}

/// When a rider who means to catch the trip reaches the stop.  With frequent
/// service riders come at random; otherwise most of them time the walk.
pub(crate) fn arrival_time(rng: &mut Pcg32, plan: &TripPlan, stop: usize) -> f64 {
    let departs = f64::from(plan.stops[stop].departure.0);
    let headway = plan.headway;
    let timed = ((headway - 300.0) / 900.0).clamp(0.0, 0.8);
    let early = if rng.random::<f32>() < timed {
        45.0 + Gamma::new(2.0, 130.0).map_or(300.0, |g: Gamma<f32>| g.sample(rng))
    } else {
        rng.random::<f32>() * headway.min(1500.0)
    };
    departs - f64::from(early.min(headway.max(600.0)))
}

/// Moves alightings toward the stops that draw riders, for trips without
/// counts.  Boardings stay the same.
pub(crate) fn follow_destinations(plan: &mut TripPlan, route: &RouteCharacter, clock: f64) {
    let morning = matches!(Band::at(clock), Band::Early | Band::AmPeak);
    let n = plan.stops.len();
    let mut load = 0.0;
    let mut weights: Vec<f32> = plan
        .stops
        .iter()
        .map(|s| {
            if !s.drop_off {
                return 0.0;
            }
            let share = route
                .destination(&s.name)
                .map_or(0.0, |d| match d.am_share {
                    Some(am) if morning => am,
                    _ => d.share,
                });
            1.0 + 1.5 * share * n as f32
        })
        .collect();
    weights[0] = 0.0;
    for i in 0..n {
        let ahead: f32 = weights[i..].iter().sum();
        let s = &mut plan.stops[i];
        s.alightings = if i + 1 == n {
            load
        } else if ahead > 0.0 {
            load * weights[i] / ahead
        } else {
            0.0
        };
        load += s.boardings - s.alightings;
        s.load = load;
    }
}

/// The moment when a train, another bus, or a school empties toward the stop,
/// so that its riders come at once.
pub(crate) fn crowd_at(
    rng: &mut Pcg32,
    plan: &TripPlan,
    stop: usize,
    route: Option<&RouteCharacter>,
    env: &Environment,
) -> Option<f64> {
    let s = &plan.stops[stop];
    let route = route?;
    let place = route.destination(&s.name)?;
    let departs = f64::from(s.departure.0);
    let bell = matches!(Band::at(departs), Band::Midday | Band::PmPeak)
        && place.draws(Purpose::School)
        && env.is_on("school-in-session");
    let chance = if bell {
        0.05 * route.situation(SituationKind::SchoolCrush, departs)
    } else if place.transfer() {
        0.06 * route.situation(SituationKind::ConnectingRiders, departs)
    } else {
        return None;
    };
    (rng.random::<f32>() < chance).then(|| departs - rng.random_range(40.0..260.0))
}
