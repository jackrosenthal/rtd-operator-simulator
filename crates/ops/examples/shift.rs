//! Drives a scripted shift, and prints the log and the debrief.

#[path = "../tests/rig/mod.rs"]
mod rig;

use rig::*;
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::Blinker;
use rtd_ops::career::Career;
use rtd_ops::dispatch::{Canned, Message};
use rtd_ops::fares::FareEvent;
use rtd_ops::incidents::Rates;
use rtd_ops::input::*;
use rtd_ops::plan::*;
use rtd_ops::{Setup, StartAt};

fn main() {
    let noon = ServiceTime::hms(12, 0, 0);
    let first = trip(
        "15",
        "Union Station",
        400.0,
        noon,
        &[
            "Colfax & Yosemite",
            "Colfax & Xenia",
            "Colfax & Verbena",
            "Colfax & Quebec",
            "Colfax & Oneida",
            "Colfax & Monaco",
            "Colfax & Krameria",
        ],
    );
    let mut second = trip(
        "20",
        "Fitzsimons",
        3640.0,
        first.end() + 540,
        &[
            "20th & Krameria",
            "20th & Monaco",
            "20th & Oneida",
            "20th & Quebec",
        ],
    );
    second.stops[3].free_running = FreeRunning::No;
    let mut a = assignment(vec![first, second]);
    a.pieces[0].start = Start::PullOut {
        division: "East Metro".into(),
        at: noon + -300,
    };
    let mut r = Rig::new(
        Setup {
            assignment: a,
            date: "2026-12-22".parse().unwrap(),
            seed: 11,
            rates: Rates::NONE,
            storm: None,
        },
        StartAt::Report,
    );

    // The yard.
    r.ops
        .inspection
        .add_defect("rear-lights", "The left brake light is out.");
    r.time = f64::from(noon.0 - 300 - 17 * 60);
    r.around.place.division = true;
    r.vehicle.engine_rpm = 0.0;
    r.tick();
    r.act(Action::SignIn);
    let ids: Vec<String> = r
        .ops
        .inspection
        .list
        .items()
        .map(|i| i.id.clone())
        .collect();
    for id in ids {
        r.act(Action::Inspect(id));
        r.wait(10.0);
    }
    r.act(Action::ResolveDefect("rear-lights".into()));
    r.act(Action::WalkAround);
    r.act(Action::LogOn {
        employee: "21070".into(),
        block: "15 1".into(),
    });
    r.act(Action::ProgramFarebox);
    r.wait_until(f64::from(noon.0 - 290));
    r.around.place.division = false;
    r.vehicle.engine_rpm = 700.0;
    r.drive(300.0, 25.0, false);
    r.pull_up(0, 0);
    r.vehicle.engine_rpm = 0.0;

    // The first trip.
    r.cabin.aboard = 6;
    r.begin(0);
    r.around.next_stop = Some(StopScene {
        stop: 1,
        waiting: 3,
        mobility_aid_waiting: true,
        ..StopScene::default()
    });
    r.pull_up(0, 1);
    r.open();
    r.controls.parking_brake = true;
    r.controls.kneel = true;
    r.controls.blinker = Blinker::Hazard;
    r.controls.ramp = true;
    r.wait(25.0);
    r.rider(1, RiderEventKind::MobilityAidBoarded);
    r.tick();
    r.act(Action::OfferSecurement(1));
    r.wait(40.0);
    for i in 2..4 {
        r.rider(i, RiderEventKind::Boarded);
    }
    r.rider(3, RiderEventKind::Fare(FareEvent::Unpaid));
    r.tick();
    r.act(Action::StateFare(3));
    r.act(Action::Send(Message::Canned(Canned::FareUnpaid)));
    r.controls.ramp = false;
    r.controls.kneel = false;
    r.wait(8.0);
    r.controls.parking_brake = false;
    r.close();
    r.pull_away();

    // A customer waits at the next stop, and the bus rolls by.
    r.around.next_stop = Some(StopScene {
        stop: 2,
        waiting: 1,
        ..StopScene::default()
    });
    r.drive(r.stop_x(0, 2) + 60.0, 30.0, false);
    r.rider(
        90,
        RiderEventKind::Comment {
            text: "The 15 drove right past me at Verbena.".into(),
            favorable: false,
        },
    );
    r.serve(0, 3);

    // Speeding makes up time, and the bus runs early.
    r.around.speed_limit = Some(35.0 * 0.44704);
    r.drive(r.stop_x(0, 6) - 700.0, 43.0, false);
    r.pull_up(0, 5);
    r.open();
    r.wait(6.0);
    r.close();
    r.pull_away();
    r.finish(0);
    r.act(Action::SweepInterior);
    r.controls.doors_open.fill(false);

    // The interline.
    r.wait(300.0);
    r.controls.parking_brake = false;
    r.vehicle.engine_rpm = 700.0;
    r.pull_up(1, 0);
    r.vehicle.engine_rpm = 0.0;
    r.cabin.aboard = 4;
    r.begin(1);
    r.serve(1, 1);
    r.around.crossing = Some(Crossing {
        id: 1,
        distance: 150.0,
        warning_active: false,
        stop_exempt: false,
        gated: true,
        quiet_zone: Some(false),
    });
    r.serve(1, 2);
    r.around.crossing = None;
    r.finish(1);
    r.act(Action::SweepInterior);
    r.act(Action::SetSign(Sign::Garage));
    r.controls.doors_open.fill(false);
    r.controls.parking_brake = false;
    r.vehicle.engine_rpm = 700.0;
    r.drive(r.x + 1500.0, 25.0, false);
    r.around.place.division = true;
    r.drive(r.x + 60.0, 8.0, true);
    r.controls.parking_brake = true;
    r.vehicle.engine_rpm = 0.0;
    r.wait(10.0);
    r.act(Action::SubmitInspectionReport);
    r.act(Action::SignOut);

    for n in &r.notices {
        println!(
            "{}  {:<12} {}",
            ServiceTime(n.time as i32),
            format!("{:?}", n.kind)
                .split(['(', ' '])
                .next()
                .unwrap_or_default(),
            n.text
        );
    }
    println!("\n{}", r.ops.debrief(&Career::default()));
    let d = r.ops.debrief(&Career::default());
    println!("Not measured: {}", d.unmeasured.join("; "));
}
