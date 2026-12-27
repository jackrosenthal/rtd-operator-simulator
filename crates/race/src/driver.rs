//! Computer drivers.

use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;

use crate::bus::{Controls, TOP};
use crate::race::{GO, Pickup, Race, Track};
use crate::{DT, wrap};

/// Sideways acceleration on which a driver counts.
const TRUST: f32 = 12.0;

/// What sets one driver apart from the next.
struct Habits {
    /// From 0 to 1.
    skill: f32,
    /// Side of the street which the driver likes, from -1 to 1.
    lane: f32,
    /// Seconds before the start at which the driver presses the pedal.
    early: f32,
}

impl Habits {
    fn new(seed: u64, i: usize) -> Self {
        let mut rng = Pcg32::seed_from_u64(seed.wrapping_mul(31).wrapping_add(i as u64));
        Self {
            skill: rng.random(),
            lane: rng.random_range(-1.0..1.0),
            early: rng.random_range(0.0..1.6),
        }
    }
}

/// What the computer does in place of racer `i`.
pub fn drive(race: &Race, track: &Track, i: usize) -> Controls {
    let habits = Habits::new(track.seed, i);
    let time = race.time();
    if race.step < GO {
        let pedal = if time > -habits.early { 1.0 } else { 0.0 };
        return Controls::new(0.0, pedal, 0);
    }
    let r = &race.racers[i];
    let (bus, body, course) = (&r.bus, &track.bodies[i], &track.course);
    let speed = bus.speed();
    let finished = race.finish(track, i).is_some();

    let reach = 8.0 + 0.5 * speed.max(0.0);
    let s = course.station(bus.along + reach);
    let room = |left: bool| (if left { s.left } else { s.right }) - body.radius - 0.7;
    let clamp = |o: f32| o.clamp(-room(false).max(0.0), room(true).max(0.0));
    // Cuts the inside of a bend.
    let bend = course.station(bus.along + reach * 1.4).curve;
    let mut offset = habits.lane * 2.5 + bend.signum() * (bend.abs() * 130.0).min(4.0);
    offset = clamp(offset);

    let mut best = f32::INFINITY;
    if track.pickups && r.pickup.is_none() && !finished {
        for (p, &back) in track.boxes().zip(&race.taken) {
            let (along, o) = course.locate(p, bus.along + 24.0);
            let ahead = along - bus.along;
            let miss = (o - bus.offset).abs();
            if back <= race.step && (6.0..45.0).contains(&ahead) && miss < best {
                (best, offset) = (miss, clamp(o));
            }
        }
    }
    let mut brake = false;
    let mut dodge = |along: f32, there: f32, slower: bool, wide: f32| {
        let ahead = along - bus.along;
        if (0.0..reach + 14.0).contains(&ahead) && (there - offset).abs() < wide && slower {
            let left = there + wide;
            let right = there - wide;
            let near = |o: f32| (o - bus.offset).abs() + 100.0 * (clamp(o) - o).abs();
            offset = clamp(if near(left) < near(right) {
                left
            } else {
                right
            });
            brake |= ahead < body.length + 2.0 && (clamp(offset) - there).abs() < wide * 0.6;
        }
    };
    for (j, other) in race.racers.iter().enumerate() {
        if j != i && other.bus.ghost == 0.0 {
            let slower = other.bus.speed() < speed + 1.0;
            dodge(other.bus.along, other.bus.offset, slower, 3.4);
        }
    }
    for c in &race.cones {
        let (along, o) = course.locate(c.position, bus.along + 10.0);
        dodge(along, o, true, 2.2);
    }

    let to = s.at(offset) - bus.position;
    let angle = wrap(to.to_angle() - bus.heading);
    let yaw = 2.0 * speed.max(3.0) * angle.sin() / to.length().max(4.0);

    // The slowest bend within the distance to brake.
    let mut limit = f32::INFINITY;
    let mut turned = 0.0;
    for k in 0..16 {
        let ahead = k as f32 * 4.0;
        let curve = course.station(bus.along + ahead).curve;
        if ahead < 30.0 {
            turned += curve * 4.0;
        }
        let there = (TRUST * (0.85 + 0.3 * habits.skill) / curve.abs().max(1e-4)).sqrt();
        limit = limit.min((there * there + 2.0 * 14.0 * ahead).sqrt());
    }
    let place = race.order(track).iter().position(|&x| x == i).unwrap_or(0);
    let lead = place as f32 / race.racers.len().max(2) as f32;
    let mut pace = TOP * (0.90 + 0.07 * habits.skill + 0.05 * lead);
    if finished {
        pace = 12.0;
    } else if bus.boost > 0.0 {
        pace = f32::INFINITY;
    }

    let mut buttons = 0;
    let side = f32::from(bus.slide);
    let steer = if bus.slide == 0 {
        let slides = habits.skill > 0.35 && turned.abs() > 0.75 && speed > 12.0;
        if slides && angle * turned > 0.0 && !finished {
            buttons |= Controls::SLIDE;
        }
        let most = (speed.max(1.0) / 10.0).min(13.5 / speed.max(1.0));
        yaw / most
    } else {
        // Holds on while the street still turns, or a little more charge pays.
        if turned * side > 0.25 && angle * side > -0.12 {
            buttons |= Controls::SLIDE;
        }
        limit *= 1.15;
        (yaw * side / (21.0 / speed.max(1.0)).min(1.5) - 0.62) / 0.38 * side
    };
    let target = limit.min(pace);
    let pedal = if speed > target + 3.0 || brake && speed > 8.0 {
        -1.0
    } else if speed > target {
        0.0
    } else {
        1.0
    };
    if wants(race, track, i, limit) && race.step.is_multiple_of(12) {
        buttons |= Controls::PICKUP;
    }
    // Backs away from a wall.
    if bus.stuck > 0.8 || speed < -0.5 && angle.abs() > 0.6 && time > 2.0 * DT {
        return Controls::new(-angle.signum(), -1.0, 0);
    }
    Controls::new(steer, pedal, buttons)
}

/// Whether now is a good time for the pickup.
fn wants(race: &Race, track: &Track, i: usize, limit: f32) -> bool {
    let here = race.racers[i].bus.along;
    let gaps = || {
        let others = race.racers.iter().enumerate().filter(move |(j, _)| *j != i);
        others.map(move |(_, r)| r.bus.along - here)
    };
    match race.racers[i].pickup {
        None => false,
        Some(Pickup::GreenWave) => limit > 30.0,
        Some(Pickup::Horn) => gaps().any(|g| g.abs() < 13.0),
        Some(Pickup::RoadWork) => gaps().any(|g| (-60.0..-18.0).contains(&g)),
        Some(Pickup::Transfer) => race
            .transfer(track, i)
            .is_some_and(|j| race.racers[j].bus.along - here > 25.0),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::body::Roster;
    use crate::course::{Course, IDS};
    use crate::{RATE, SEATS};

    #[test]
    fn eight_drivers_finish_on_every_course() {
        let roster = Roster::load().unwrap();
        for id in IDS {
            let course = Arc::new(Course::load(id).unwrap());
            let models = roster.models();
            let track = Track {
                bodies: (0..SEATS).map(|i| models[i % models.len()].body).collect(),
                laps: 2,
                pickups: true,
                seed: 7,
                course,
            };
            let mut race = Race::new(&track, &[true; SEATS]);
            let (mut returns, mut blows) = (0, 0);
            for _ in 0..RATE * 360 {
                for i in 0..SEATS {
                    race.racers[i].controls = drive(&race, &track, i);
                }
                let before = race.clone();
                race.step(&track);
                for (a, b) in before.racers.iter().zip(&race.racers) {
                    returns += u32::from(b.bus.ghost > 1.9 && a.bus.ghost == 0.0);
                    blows += u32::from(b.bus.blow > a.bus.blow + 3.0);
                }
                if (0..SEATS).all(|i| race.finish(&track, i).is_some()) {
                    break;
                }
            }
            for i in race.order(&track) {
                let laps = &race.racers[i].laps;
                let length = track.bodies[i].length;
                println!("{id}: {length:.1} m bus, laps {laps:.1?}");
            }
            println!("{id}: {returns} returns to the street, {blows} blows");
            assert!(race.fits(&track));
            assert!((0..SEATS).all(|i| race.finish(&track, i).is_some()));
            assert!(returns < 8);
        }
    }
}
