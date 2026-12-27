//! Rides without a player: a check of a whole trip, pictures, and films.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use glam::{DVec3, Vec2};
use rtd_core::geo;
use rtd_core::time::ServiceTime;
use rtd_render::{Capture, Gpu};

use super::{Ride, Stance, comfort, interior};
use crate::app::Game;
use crate::config::Config;
use crate::data::{Catalog, load_world};
use crate::headless::WorkArgs;
use crate::input::Command;
use crate::sim::{PLAYER, Realism, Sim};
use crate::view::camera::Rig;

/// A car, and meters behind the car's front, less than 0 for the left side.
#[derive(Clone, Copy, Debug)]
pub struct Near(pub usize, pub f32);

pub fn near(text: &str) -> Result<Near, String> {
    let wrong = || "write the seat as CAR,METERS, e.g., 0,12.5".to_owned();
    let (car, x) = text.split_once(',').ok_or_else(wrong)?;
    let car = car.trim().parse().map_err(|_| wrong())?;
    Ok(Near(car, x.trim().parse().map_err(|_| wrong())?))
}

impl Near {
    /// The window seat closest to the place.
    pub fn seat(self, sim: &Sim) -> Option<(usize, usize)> {
        let Self(car, x) = self;
        let seats = interior(sim, car)?.seats.iter().enumerate();
        let side = seats.filter(|(_, s)| s.window && (s.pos.y > 0.0) == (x < 0.0));
        let far = |s: &rtd_passengers::Seat| (s.pos.x + x.abs()).abs();
        side.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))
            .map(|s| (car, s.0))
    }
}

/// Rides a trip from end to end without pictures: changes seats, asks for a
/// stop, and gets off and on again on the way.  Prints what a rider would
/// notice.
pub fn check(catalog: &Catalog, work: &WorkArgs, seat: Option<Near>) -> Result<()> {
    /// Seconds per frame.
    const DT: f32 = 1.0 / 30.0;
    /// Meters which the eyes may move within the vehicle in a frame.
    const LEAP: f64 = 0.12;
    /// Seconds of standing with closed doors worth a line.
    const LONG: f64 = 60.0;
    let job = work.job(catalog)?;
    let realism = Realism {
        incidents: 0.0,
        ridership: 1.0,
        traffic: 1.0,
    };
    let mut sim = Sim::new(catalog, load_world(&catalog.dir), job, realism, true)?;
    let seat = seat.and_then(|s| s.seat(&sim));
    let mut ride = Ride::new(&mut sim, seat);
    let mut rig = Rig::default();
    rig.mode = crate::view::camera::Mode::Passenger;
    let plan = sim.trip_plan().context("no trip")?.clone();
    let last = plan.stops.len() - 1;
    let end = f64::from(plan.end().0) + 3600.0;
    println!(
        "{} to {}, {} stops",
        plan.route,
        plan.headsign,
        plan.stops.len()
    );
    let clock = |t: f64| ServiceTime(t as i32);
    let place = |sim: &Sim| {
        let (lat, lon) = geo::unproject(sim.player.lead().position.truncate());
        format!("{:.0} m, {lat:.5}, {lon:.5}", sim.dist)
    };
    let (mut faults, mut named, mut served) = (0, Vec::new(), Vec::new());
    let (mut stands, mut longest) = (0.0f64, 0.0f64);
    let mut eye: Option<DVec3> = None;
    let mut done = [false; 4];
    let mut jolts = 0;
    let mut frame = 0u64;
    while ride.end.is_none() && sim.time < end {
        sim.stream_all(400.0);
        for _ in 0..4 {
            sim.step();
            let c = comfort(&sim, 0);
            if let Some(kind) = c.harsh {
                jolts += 1;
                println!(
                    "{}  a jolt: {kind:?}, {:.1} m/s² along, {:.1} aside, at {:.1} m/s, {}",
                    clock(sim.time),
                    c.longitudinal,
                    c.lateral,
                    sim.speed(),
                    place(&sim)
                );
            }
        }
        frame += 1;
        let share = sim.dist / plan.stops[last].dist;
        let doors = ride.serves(&sim);
        let press = |ride: &mut Ride, sim: &mut Sim, c| {
            if let Some(says) = ride.command(c, sim).0 {
                println!("{}  {says}", clock(sim.time));
            }
        };
        let rests = ride.walk.is_none();
        if !done[0] && share > 0.15 && rests && !doors {
            let count = interior(&sim, 0).map_or(0, |i| i.seats.len());
            let to = (0..count).rev().find(|&s| ride.free(&sim, 0, s));
            if let Some(s) = to {
                ride.sit(&mut sim, s);
                done[0] = ride.walk.is_some();
                println!("{}  moves to seat {s}", clock(sim.time));
            }
        }
        if !done[1] && share > 0.3 && !doors {
            press(&mut ride, &mut sim, Command::Riders);
            done[1] = true;
        }
        if !done[2] && share > 0.45 && rests && !doors {
            press(&mut ride, &mut sim, Command::RearDoor);
            done[2] = true;
        }
        if done[2] && !done[3] && rests && ride.outside() {
            press(&mut ride, &mut sim, Command::FrontDoor);
            done[3] = !ride.outside();
            if !done[3] {
                println!("{}  FAULT: cannot get back on", clock(sim.time));
                faults += 1;
                break;
            }
        }
        ride.step(&mut sim, Vec2::ZERO, rig.turned(), DT);
        ride.follow(&sim, 1.0, &mut rig, DT);

        let now = rig.perch.context("no eyes")?.eye;
        if let Some(before) = eye.replace(now)
            && before.distance(now) > LEAP
        {
            println!(
                "{}  FAULT: the eyes leap {:.2} m at {}",
                clock(sim.time),
                before.distance(now),
                place(&sim)
            );
            faults += 1;
        }
        if let Stance::Seat { car, seat } = ride.stance {
            let sits = |r: &rtd_passengers::Rider| {
                r.seat == Some(seat as u16)
                    && matches!(r.place, rtd_passengers::Place::Aboard { car: c, .. }
                        if usize::from(c) == car)
            };
            if sim.riders.aboard(PLAYER).any(sits) {
                println!("{}  FAULT: somebody sits on the player", clock(sim.time));
                faults += 1;
            }
        }
        if let Some((_, stop)) = sim.called
            && named.last() != Some(&stop)
        {
            named.push(stop);
        }
        let open = sim.controls.doors_open.contains(&true);
        if open
            && let Some(b) = sim.riders.cabin(PLAYER).and_then(|c| c.berthed)
            && served.last() != Some(&b)
        {
            println!("{}  stops at {}", clock(sim.time), plan.stops[b].name);
            served.push(b);
        }
        if sim.speed().abs() < 0.2 && !open {
            stands += f64::from(DT);
        } else {
            if stands > LONG {
                println!(
                    "{}  stood for {stands:.0} s at {}",
                    clock(sim.time),
                    place(&sim)
                );
            }
            longest = longest.max(stands);
            stands = 0.0;
        }
        sim.notices.clear();
    }
    for s in served.iter().filter(|&&s| s > 0 && !named.contains(&s)) {
        println!("FAULT: nobody named {}", plan.stops[*s].name);
        faults += 1;
    }
    match &ride.end {
        Some(e) => println!("{}.  {}", e.title, e.text),
        None => {
            println!("FAULT: the ride did not end, at {}", place(&sim));
            faults += 1;
        }
    }
    println!(
        "{} stops, {} named; {jolts} jolts; stood {longest:.0} s at most; {} minutes; {faults} faults",
        served.len(),
        named.len(),
        frame / 1800
    );
    ensure!(faults == 0, "{faults} faults");
    Ok(())
}

/// Brings a ride in `game` to what a picture shows: `ride` after some seconds,
/// `ride-off` beside the vehicle, or `ride-end` at the last stop.
pub fn pose(game: &mut Game, name: &str, after: f64, at: Option<f64>) -> Result<()> {
    const DT: f64 = 0.05;
    let sim = |g: &mut Game| -> Result<f64> { Ok(g.play_mut().context("no ride")?.sim.dist) };
    let mut to = at;
    if name == "ride-end" {
        let p = game.play_mut().context("no ride")?;
        let end = p.sim.trip_plan().and_then(|t| Some(t.stops.last()?.dist));
        to = end.map(|d| d - 200.0);
    }
    if let Some(at) = to {
        let p = game.play_mut().context("no ride")?;
        p.sim.jump(at);
        let events = p.sim.stream_all(500.0);
        game.load(events);
    }
    for _ in 0..(after / DT) as u64 {
        game.tick(DT, Vec2::ZERO);
    }
    let until = |game: &mut Game, what: &dyn Fn(&crate::play::Play) -> bool| -> Result<()> {
        for _ in 0..(900.0 / DT) as u64 {
            if what(game.play_mut().context("no ride")?) {
                return Ok(());
            }
            game.tick(DT, Vec2::ZERO);
        }
        anyhow::bail!("nothing happened at {:.0} m", sim(game)?)
    };
    let ride = |p: &crate::play::Play, f: fn(&Ride) -> bool| p.ride.as_ref().is_some_and(f);
    match name {
        "ride-off" => {
            let p = game.play_mut().context("no ride")?;
            p.press(Command::RearDoor);
            until(game, &|p| ride(p, |r| r.outside() && r.walk.is_none()))?;
        }
        "ride-end" => until(game, &|p| ride(p, |r| r.end.is_some()))?,
        _ => {}
    }
    let p = game.play_mut().context("no ride")?;
    let events = p.sim.stream_all(800.0);
    game.load(events);
    game.view_mut().renderer.flush_uploads();
    Ok(())
}

/// Films a ride at 30 frames per second, with a rider who looks around.
#[allow(clippy::too_many_arguments)]
pub fn film(
    config: Config,
    dir: std::path::PathBuf,
    work: &WorkArgs,
    folder: &Path,
    (width, height): (u32, u32),
    at: Option<f64>,
    seat: Option<Near>,
    seconds: f64,
) -> Result<()> {
    const DT: f64 = 1.0 / 30.0;
    /// Seconds, and degrees to the left and up from straight ahead.
    const LOOKS: [(f32, f32, f32); 6] = [
        (0.0, 0.0, -3.0),
        (4.0, 0.0, -3.0),
        (7.0, -70.0, -5.0),
        (13.0, -78.0, -5.0),
        (17.0, 25.0, -6.0),
        (22.0, 0.0, -3.0),
    ];
    crate::files::protect();
    std::fs::create_dir_all(folder)?;
    let job = work.job(&crate::headless::catalog(&dir)?)?;
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, width, height);
    game.open("ride", &work.route, Some(job))?;
    while game.busy() {
        game.frame(DT, egui::RawInput::default(), Vec2::ZERO, capture.target());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if let Some(s) = seat {
        game.take_seat(s);
    }
    pose(&mut game, "ride", 8.0, at)?;
    let look = |t: f32| {
        let i = LOOKS.partition_point(|l| l.0 <= t).max(1);
        let (a, b) = (LOOKS[i - 1], LOOKS[i.min(LOOKS.len() - 1)]);
        let share = ((t - a.0) / (b.0 - a.0).max(0.01)).clamp(0.0, 1.0);
        let ease = share * share * (3.0 - 2.0 * share);
        Vec2::new(a.1, a.2)
            .lerp(Vec2::new(b.1, b.2), ease)
            .map(f32::to_radians)
    };
    let mut before = look(0.0);
    for i in 0..(seconds / DT) as u32 {
        let now = look(i as f32 * DT as f32);
        let turn = now - before;
        before = now;
        game.view_mut().rig.turn(turn.x, turn.y);
        game.frame(DT, egui::RawInput::default(), Vec2::ZERO, capture.target());
        capture.save_png(&gpu, &folder.join(format!("{i:04}.png")))?;
    }
    println!("{}", folder.display());
    Ok(())
}
