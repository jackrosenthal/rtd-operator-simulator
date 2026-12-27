//! Drives RTD buses by the rules through junctions with flashing signals, or
//! with signs alone.  Needs the built packs, and passes without them.

mod driver;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use driver::Drive;
use rtd_core::{geo, pack};
use rtd_schedule::Schedule;
use rtd_world::{StreamConfig, World};

/// Latitude, longitude, and hours.
const PLACES: [(f64, f64, f64); 8] = [
    // 15th and California, where trains cross at a signal without gates.
    (39.744240, -104.993340, 12.0),
    (39.744240, -104.993340, 17.0),
    // 32nd and Tejon, which flashes at night.
    (39.762039, -105.011183, 5.0),
    // Via Varra and Midway.
    (39.941115, -105.124158, 8.0),
    // Civic Center.
    (39.739900, -104.986700, 5.0),
    // Colfax and Oneida, which flashes at night.
    (39.740180, -104.907800, 5.0),
    // Downtown Boulder.
    (40.017280, -105.276600, 7.5),
    // South Broadway and Mississippi.
    (39.696666, -104.987378, 5.0),
];

#[test]
fn nobody_drives_into_a_bus_with_the_right_of_way() {
    let data = pack::data_dir();
    if !data.join("pack/roads.bin").exists() {
        eprintln!("skipped: no packs in {}", data.display());
        return;
    }
    let world = World::load(&data, StreamConfig::default()).unwrap();
    let day = Arc::new(
        Schedule::load(&data)
            .unwrap()
            .day("2026-10-14".parse().unwrap()),
    );
    let drives: Vec<(String, Drive)> = PLACES
        .iter()
        .flat_map(|&(lat, lon, hour)| {
            let trips = driver::first_trips(&day, hour * 3600.0);
            let near = Some((geo::project(lat, lon), 200.0));
            let drive = |t: driver::Trip| {
                [1, 2, 3].map(|seed| {
                    let name = format!("{}/{} seed {seed}", t.route, t.direction);
                    let drive = Drive {
                        world: &world,
                        day: &day,
                        vehicle: t.vehicle,
                        trip: t.trip,
                        seed,
                        near,
                    };
                    (name, drive)
                })
            };
            trips.into_iter().flat_map(drive).collect::<Vec<_>>()
        })
        .collect();
    let (next, minutes) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let work = || {
        let mut hits = Vec::new();
        while let Some((name, d)) = drives.get(next.fetch_add(1, Ordering::Relaxed)) {
            let Some(r) = d.run() else { continue };
            minutes.fetch_add(r.minutes as usize, Ordering::Relaxed);
            let fault = |t: &&driver::Touch| t.across && t.speed > 1.0;
            println!(
                "{name}: {:.1} km, {:.0} s late, held at {:?}",
                r.kilometers, r.late, r.holds
            );
            let tell = |t: &driver::Touch| format!("{name}: {:?} {}", t.kind, t.text);
            hits.extend(r.touches.iter().filter(fault).map(tell));
            // The bus's path leads through a place where others wait.
            for t in r.touches.iter().filter(|t| t.speed <= 1.0 && t.bus > 3.0) {
                println!("drove into someone who stood: {}", tell(t));
            }
        }
        hits
    };
    let hits: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let minutes = minutes.into_inner();
    println!("{} hits in {minutes} minutes of driving", hits.len());
    assert!(minutes > 60, "drove for only {minutes} minutes");
    assert!(hits.is_empty(), "{}", hits.join("\n"));
}
