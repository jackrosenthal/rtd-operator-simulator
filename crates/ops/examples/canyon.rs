//! Drives a snowy canyon with ski bags aboard, once with care and once at
//! full speed, and prints both debriefs.

#[path = "../tests/rig/mod.rs"]
mod rig;

use rig::*;
use rtd_core::time::ServiceTime;
use rtd_ops::career::Career;
use rtd_ops::incidents::Rates;
use rtd_ops::input::*;
use rtd_ops::plan::MountainRoad;
use rtd_ops::storm::Storm;
use rtd_ops::{Setup, StartAt};

fn main() {
    for (share, chains) in [(0.45, true), (1.05, false)] {
        run(share, chains);
    }
}

fn run(share: f64, chains: bool) {
    let mut t = trip(
        "NB",
        "Nederland",
        0.0,
        ServiceTime::hms(8, 10, 0),
        &[
            "Downtown Boulder Station",
            "Canyon & 9th",
            "Boulder Canyon & Sugarloaf",
            "Barker Reservoir",
            "Nederland Park-n-Ride",
        ],
    );
    // Four kilometers between stops in the canyon, at 35 mph.
    for (i, s) in t.stops.iter_mut().enumerate().skip(2) {
        let n = i.min(3) - 1;
        s.dist += 4000.0 * n as f64;
        s.arrival = s.arrival + 260 * n as i32;
        s.departure = s.arrival;
    }
    let length = (t.stops[4].dist + 20.0) as f32;
    t.path[1][0] = length;
    t.path_dist[1] = length;
    t.mountain = Some(MountainRoad {
        name: "Boulder Canyon".into(),
        from: 1,
        to: 3,
    });
    let mut r = Rig::new(
        Setup {
            assignment: assignment(vec![t]),
            date: "2026-12-22".parse().unwrap(),
            seed: 4,
            rates: Rates::NONE,
            storm: Some(Storm { severity: 0.8 }),
        },
        StartAt::Trip { trip: 0, stop: 0 },
    );
    r.cabin.aboard = 14;
    r.begin(0);
    r.pull_up(0, 1);
    r.controls.parking_brake = true;
    r.rider(1, RiderEventKind::BagStowRequested { bags: 2 });
    r.wait(4.0);
    r.cabin.in_seat = false;
    r.controls.luggage_doors_open[0] = true;
    for _ in 0..2 {
        r.wait(25.0);
        r.rider(1, RiderEventKind::BagStowed { seat: true });
    }
    r.wait(5.0);
    if chains {
        r.around.traction = Traction::Chains;
        r.wait(60.0);
    }
    r.controls.luggage_doors_open[0] = false;
    r.tick();
    r.act(Action::CheckBays);
    r.cabin.in_seat = true;
    r.open();
    r.wait(10.0);
    r.controls.parking_brake = false;
    r.close();
    r.pull_away();
    r.around.surface = RoadSurface::PackedSnow;
    r.around.chain_law = true;
    let mph = 35.0 * share;
    for s in 2..4 {
        r.drive(r.stop_x(0, s) - 60.0, mph, false);
        r.pull_up_at(0, s, mph);
        r.open();
        r.wait(12.0);
        r.close();
        r.drive(r.x + 40.0, mph, false);
    }
    r.around.surface = RoadSurface::Wet;
    r.around.chain_law = false;
    r.pull_up_at(0, 4, 20.0);
    r.open();
    r.controls.parking_brake = true;
    r.rider(1, RiderEventKind::BagRetrievalRequested { bags: 2 });
    r.wait(6.0);
    r.cabin.in_seat = false;
    r.controls.doors_open.fill(false);
    r.wait(2.0);
    r.controls.luggage_doors_open[0] = true;
    for _ in 0..2 {
        r.wait(12.0);
        r.rider(1, RiderEventKind::BagSetOut { claimed: true });
        r.rider(1, RiderEventKind::BagRetrieved);
    }
    r.rider(
        1,
        RiderEventKind::TipOffered {
            cents: 500,
            extra_effort: true,
        },
    );
    r.tick();
    r.act(Action::ReplyToTip {
        rider: 1,
        accepted: true,
    });
    r.controls.luggage_doors_open[0] = false;
    r.cabin.aboard = 0;
    r.vehicle.engine_rpm = 0.0;
    r.tick();
    r.act(Action::CheckBays);
    r.act(Action::SweepInterior);
    r.ops.close();
    let d = r.ops.debrief(&Career::default());
    for line in &d.narrative {
        println!("{line}");
    }
    println!("\n{d}\n{}\n", "-".repeat(72));
}
