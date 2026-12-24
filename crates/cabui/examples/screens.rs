//! Writes a PNG of every display in each state.  With a GTFS feed, writes
//! contact sheets of the signs for every route and headsign instead.
//!
//! `cargo run -p rtd-cabui --example screens -- OUT_DIR [GTFS_DIR]`

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rtd_cabui::light_rail::{
    AnnouncementPanel, ConsoleButton, ConsoleButtons, ConsoleDisplay, TrainCodePanel,
};
use rtd_cabui::rail::{
    Aspect, CabSignal, Car, ControlDisplay, Indication, RailInput, Target, TrainControl,
    TrainDisplay,
};
use rtd_cabui::signs::{Odk, Sign, SignKind, SoftKey};
use rtd_cabui::{
    Block, Cluster, Device, DeviceInput, FareLevel, FareResult, Farebox, FareboxKey, Image, Key,
    Maneuver, Occurrence, Operator, PaperTicket, Progress, ShiftSelector, SignInput, StopPlan,
    Telltale, Terminal, TicketFace, TicketKind, TripPlan, Turn, Validator,
};
use rtd_core::time::ServiceTime;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

struct Shots {
    dir: PathBuf,
}

impl Shots {
    fn save(&self, name: &str, device: &mut impl Device) -> Result<()> {
        let mut image = device.image();
        anyhow::ensure!(device.draw(&mut image), "{name} equals the previous shot");
        // Night shots show the dimmed screen.  Panels without light show as in
        // daylight.
        let level = (device.luminance() / 500.0).clamp(0.0, 1.0).powf(1.0 / 2.2);
        if (0.01..0.95).contains(&level) && !name.starts_with("sign") {
            for p in image.data_mut().as_chunks_mut::<4>().0 {
                for c in &mut p[..3] {
                    *c = (f32::from(*c) * level) as u8;
                }
            }
        }
        self.write(name, &image)
    }

    fn write(&self, name: &str, image: &Image) -> Result<()> {
        image.save_png(self.dir.join(format!("{name}.png")))?;
        Ok(())
    }
}

fn hm(h: i32, m: i32) -> ServiceTime {
    ServiceTime::hms(h, m, 0)
}

fn stop(name: &str, h: i32, m: i32, timepoint: bool, transfers: &[&str]) -> StopPlan {
    StopPlan {
        name: name.to_owned(),
        arrival: hm(h, m),
        departure: hm(h, m),
        timepoint,
        transfers: transfers.iter().map(|&t| t.to_owned()).collect(),
    }
}

fn scenario() -> DeviceInput {
    let trip = |headsign: &str, h: i32| TripPlan {
        route: "1".to_owned(),
        headsign: headsign.to_owned(),
        stops: vec![
            stop(
                "Civic Center Station",
                h,
                25,
                true,
                &["0", "8", "10", "16", "19"],
            ),
            stop("Santa Fe Dr & W 13th Ave", h, 36, false, &[]),
            stop("Kalamath St & W 14th Ave", h, 38, true, &["9", "30", "52"]),
            stop("Stout St & W Colfax Ave", h, 39, false, &[]),
            stop("Stout St & 16th St", h, 40, true, &["D", "H", "L"]),
            stop("18th St & Champa St", h, 42, false, &[]),
            stop("Lakewood Commons", h, 58, true, &["3", "9", "76"]),
        ],
    };
    DeviceInput {
        time: 9.0 * 3600.0 + 37.0 * 60.0,
        vehicle: "6671".to_owned(),
        operators: vec![Operator {
            employee: "13186".to_owned(),
            name: "R. Alvarez".to_owned(),
        }],
        blocks: vec![Block {
            route: "1".to_owned(),
            radio_route: 1,
            number: 1,
            trips: (7..18)
                .map(|h| {
                    if h % 2 == 0 {
                        trip("Civic Center Stn", h)
                    } else {
                        trip("Lakewood Commons via W 1st Ave", h)
                    }
                })
                .collect(),
        }],
        assigned_block: Some(0),
        ..DeviceInput::default()
    }
}

fn run(device: &mut impl Device, input: &DeviceInput, seconds: f32) {
    let steps = (seconds / 0.05).ceil() as usize;
    for _ in 0..steps {
        device.update(input, 0.05);
    }
}

fn tap(device: &mut impl Device, input: &DeviceInput, x: f32, y: f32) {
    run(device, input, 0.15);
    device.touch(x, y);
    device.release();
    run(device, input, 0.25);
}

fn event(device: &mut impl Device, input: &mut DeviceInput, event: Occurrence) {
    input.events = vec![event];
    device.update(input, 0.05);
    input.events.clear();
}

fn tapped(message: &str, media: &str, cents: u32) -> Occurrence {
    Occurrence::Tapped(FareResult {
        message: message.to_owned(),
        media: media.to_owned(),
        cents,
        expires: Some(hm(12, 37)),
    })
}

fn terminal(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    let mut t = Terminal::default();
    run(&mut t, &input, 6.0);
    shots.save("terminal-00-boot", &mut t)?;
    run(&mut t, &input, 7.0);
    shots.save("terminal-01-operator-id", &mut t)?;
    for d in [9, 9, 9] {
        t.key(Key::Digit(d));
    }
    t.key(Key::Enter);
    run(&mut t, &input, 0.2);
    shots.save("terminal-02-wrong-operator", &mut t)?;
    for d in [1, 3, 1, 8, 6] {
        t.key(Key::Digit(d));
    }
    t.key(Key::Enter);
    run(&mut t, &input, 0.2);
    shots.save("terminal-03-confirm-operator", &mut t)?;
    tap(&mut t, &input, 135.0, 445.0);
    shots.save("terminal-04-status", &mut t)?;
    tap(&mut t, &input, 260.0, 445.0);
    shots.save("terminal-05-block-wait", &mut t)?;
    run(&mut t, &input, 4.5);
    shots.save("terminal-06-block-login", &mut t)?;
    tap(&mut t, &input, 260.0, 445.0);
    shots.save("terminal-07-block-number", &mut t)?;
    for d in [Key::Digit(1), Key::Enter, Key::Digit(7), Key::Enter] {
        t.key(d);
    }
    run(&mut t, &input, 0.2);
    shots.save("terminal-08-wrong-block", &mut t)?;
    for d in [Key::Digit(1), Key::Enter, Key::Digit(1), Key::Enter] {
        t.key(d);
    }
    run(&mut t, &input, 0.2);
    tap(&mut t, &input, 135.0, 445.0);
    shots.save("terminal-09-trips", &mut t)?;
    tap(&mut t, &input, 135.0, 445.0);

    input.progress = Some(Progress {
        block: 0,
        trip: 2,
        next_stop: Some(1),
        distance: 196.0,
        deviation: Some(20.0),
        off_route: false,
        maneuver: Some(Maneuver {
            turn: Turn::KeepLeft,
            distance: 27.0,
            onto: None,
        }),
    });
    run(&mut t, &input, 0.2);
    shots.save("terminal-10-home-on-time", &mut t)?;
    let progress = input.progress.as_mut().context("the trip is set")?;
    progress.deviation = Some(225.0);
    progress.distance = -12.0;
    progress.maneuver = Some(Maneuver {
        turn: Turn::Right,
        distance: 640.0,
        onto: Some("Stout St".to_owned()),
    });
    input.stop_requested = true;
    input.radio.wlan = true;
    run(&mut t, &input, 0.2);
    shots.save("terminal-11-home-late-stop-requested", &mut t)?;
    input.stop_requested = false;
    let progress = input.progress.as_mut().context("the trip is set")?;
    progress.deviation = Some(-195.0);
    progress.maneuver = Some(Maneuver {
        turn: Turn::Arrive,
        distance: 640.0,
        onto: None,
    });
    run(&mut t, &input, 0.2);
    shots.save("terminal-12-home-early", &mut t)?;
    input
        .progress
        .as_mut()
        .context("the trip is set")?
        .off_route = true;
    run(&mut t, &input, 0.2);
    shots.save("terminal-13-home-off-route", &mut t)?;
    input
        .progress
        .as_mut()
        .context("the trip is set")?
        .off_route = false;
    input.radio.data = false;
    input.radio.satellites = None;
    tap(&mut t, &input, 70.0, 445.0);
    shots.save("terminal-14-talk-request", &mut t)?;
    tap(&mut t, &input, 135.0, 445.0);
    shots.save("terminal-15-fallback-request-sent", &mut t)?;
    input.radio.data = true;
    input.radio.satellites = Some(12);
    run(&mut t, &input, 3.0);
    shots.save("terminal-16-request-received", &mut t)?;
    tap(&mut t, &input, 200.0, 210.0);
    shots.save("terminal-17-connections", &mut t)?;
    tap(&mut t, &input, 580.0, 150.0);
    tap(&mut t, &input, 190.0, 420.0);
    shots.save("terminal-18-navigation", &mut t)?;
    tap(&mut t, &input, 580.0, 430.0);
    shots.save("terminal-19-priority-request", &mut t)?;
    tap(&mut t, &input, 260.0, 445.0);

    let message = |text: &str, priority| Occurrence::Message {
        text: text.to_owned(),
        priority,
    };
    event(&mut t, &mut input, message("Contact Base", false));
    event(
        &mut t,
        &mut input,
        message("Detour on Stout St at 16th St.  Use California St.", false),
    );
    tap(&mut t, &input, 580.0, 150.0);
    shots.save("terminal-20-home-messages-waiting", &mut t)?;
    tap(&mut t, &input, 580.0, 220.0);
    shots.save("terminal-21-messages", &mut t)?;
    tap(&mut t, &input, 120.0, 60.0);
    shots.save("terminal-22-new-message", &mut t)?;
    tap(&mut t, &input, 190.0, 445.0);
    tap(&mut t, &input, 190.0, 445.0);
    shots.save("terminal-23-emergencies", &mut t)?;
    event(
        &mut t,
        &mut input,
        message("Running hot, hold at next zone", true),
    );
    run(&mut t, &input, 0.2);
    shots.save("terminal-24-priority-message", &mut t)?;
    tap(&mut t, &input, 260.0, 445.0);

    tap(&mut t, &input, 580.0, 150.0);
    input.doors_open = true;
    input.at_stop = true;
    for (message, media, cents) in [
        ("fare", "TAP-N-RIDE", 275),
        ("transfer", "MYRIDE", 0),
        ("discount-stored-value", "SV DISC SHOW ID", 865),
        ("expired", "TICKET", 0),
        ("fare", "ECOPASS", 0),
    ] {
        event(&mut t, &mut input, tapped(message, media, cents));
        input.time += 11.0;
    }
    run(&mut t, &input, 0.2);
    shots.save("terminal-25-smartmedia", &mut t)?;
    tap(&mut t, &input, 70.0, 445.0);
    shots.save("terminal-26-fares", &mut t)?;
    tap(&mut t, &input, 260.0, 445.0);
    tap(&mut t, &input, 320.0, 445.0);
    shots.save("terminal-27-passes", &mut t)?;
    tap(&mut t, &input, 309.0, 100.0);
    tap(&mut t, &input, 65.0, 210.0);
    shots.save("terminal-28-passes-printed", &mut t)?;
    tap(&mut t, &input, 450.0, 256.0);
    shots.save("terminal-29-passes-airport", &mut t)?;
    tap(&mut t, &input, 580.0, 360.0);
    shots.save("terminal-30-settings", &mut t)?;
    tap(&mut t, &input, 140.0, 140.0);
    shots.save("terminal-31-printer", &mut t)?;
    tap(&mut t, &input, 580.0, 80.0);
    shots.save("terminal-32-log-off", &mut t)?;
    tap(&mut t, &input, 580.0, 150.0);
    input.doors_open = false;
    input.ambient_light = 0.0;
    input.time = 21.0 * 3600.0;
    run(&mut t, &input, 0.2);
    shots.save("terminal-33-home-night", &mut t)?;
    Ok(())
}

fn validator(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    let mut v = Validator::default();
    run(&mut v, &input, 5.0);
    shots.save("validator-0-boot", &mut v)?;
    run(&mut v, &input, 5.0);
    shots.save("validator-0-config", &mut v)?;
    run(&mut v, &input, 5.0);
    shots.save("validator-0-diagnostics", &mut v)?;
    let mut v = Validator::booted();
    run(&mut v, &input, 0.1);
    shots.save("validator-1-idle", &mut v)?;
    for (name, message, cents) in [
        ("2-valid", "fare", 275),
        ("3-transfer", "transfer", 0),
        ("4-show-id", "show-id", 0),
        ("5-expired", "expired", 0),
        ("6-try-again", "read-error", 0),
        ("7-already-tapped", "already-tapped", 0),
        ("8-insufficient", "insufficient", 90),
    ] {
        event(&mut v, &mut input, tapped(message, "MYRIDE", cents));
        run(&mut v, &input, 0.5);
        shots.save(&format!("validator-{name}"), &mut v)?;
    }
    run(&mut v, &input, 3.0);
    input.fare_level = FareLevel::Airport;
    input.ambient_light = 0.0;
    run(&mut v, &input, 0.1);
    shots.save("validator-9-idle-airport-night", &mut v)
}

fn farebox(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    let mut f = Farebox::default();
    run(&mut f, &input, 0.1);
    f.press(FareboxKey::Hash);
    run(&mut f, &input, 1.2);
    shots.save("farebox-0-fare-set", &mut f)?;
    let mut keys = vec![FareboxKey::Digit(1), FareboxKey::Hash];
    keys.extend([1, 3, 1, 8, 6].map(FareboxKey::Digit));
    for key in keys {
        f.press(key);
    }
    shots.save("farebox-1-employee", &mut f)?;
    f.press(FareboxKey::Hash);
    f.press(FareboxKey::Digit(1));
    f.press(FareboxKey::Dump);
    run(&mut f, &input, 2.5);
    event(&mut f, &mut input, Occurrence::CashInserted { cents: 100 });
    shots.save("farebox-2-partial", &mut f)?;
    event(&mut f, &mut input, Occurrence::CashInserted { cents: 200 });
    shots.save("farebox-3-over", &mut f)
}

fn sign(kind: SignKind, sign: &SignInput, input: &DeviceInput) -> Sign {
    let mut s = Sign::new(kind);
    let input = DeviceInput {
        sign: sign.clone(),
        ..input.clone()
    };
    s.update(&input, 0.05);
    s
}

fn controller(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    input.sign.trip = Some(("GS".to_owned(), "Federal Center Station".to_owned()));
    let mut o = Odk::default();
    run(&mut o, &input, 0.1);
    shots.save("odk-0-preview", &mut o)?;
    o.press(SoftKey::DestA);
    for d in [0, 7, 2] {
        o.key(Key::Digit(d));
    }
    shots.save("odk-1-entry", &mut o)?;
    o.key(Key::Digit(8));
    o.key(Key::Enter);
    run(&mut o, &input, 3.0);
    shots.save("odk-2-updating", &mut o)?;
    run(&mut o, &input, 3.0);
    o.press(SoftKey::DestA);
    for d in [9, 9, 9, 9] {
        o.key(Key::Digit(d));
    }
    o.key(Key::Enter);
    shots.save("odk-3-wrong-code", &mut o)
}

fn dash(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    input.speed = 14.0;
    input.cluster.gear = 'D';
    input.cluster.energy = 0.72;
    input.cluster.power = 96_000.0;
    input.cluster.odometer = 87_654_321.0;
    input.cluster.outside = Some(-4.0);
    let mut c = Cluster::default();
    c.update(&input, 0.1);
    shots.save("cluster-0-driving", &mut c)?;
    input.speed = 0.0;
    input.cluster.gear = 'N';
    input.cluster.energy = 0.14;
    input.cluster.power = 4_000.0;
    input.cluster.air_secondary = 420_000.0;
    input.cluster.telltales = vec![
        Telltale::LeftTurn,
        Telltale::RightTurn,
        Telltale::ParkingBrake,
        Telltale::LowAir,
        Telltale::DoorOpen,
        Telltale::RampOut,
        Telltale::StopRequested,
    ];
    c.update(&input, 0.1);
    shots.save("cluster-1-stopped", &mut c)?;
    let mut s = ShiftSelector::default();
    s.update(&input, 0.1);
    shots.save("shift-selector", &mut s)
}

fn train(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    let car = |number: &str| Car {
        number: number.to_owned(),
        doors_left: false,
        doors_right: false,
        fault: false,
    };
    let rail = RailInput {
        line: "L".to_owned(),
        train: "17".to_owned(),
        cars: vec![car("351A"), car("327B"), car("319A")],
        effort: -1.0,
        indications: vec![Indication::DiscBrakes],
        lamps: vec![
            ConsoleButton::TrainStop,
            ConsoleButton::PantographUp,
            ConsoleButton::ReleaseRight,
            ConsoleButton::TurnRight,
        ],
        ..RailInput::default()
    };
    input.rail = Some(rail.clone());
    let mut d = ConsoleDisplay::default();
    d.update(&input, 0.1);
    shots.save("console-0-starting", &mut d)?;
    let mut buttons = ConsoleButtons::default();
    buttons.update(&input, 0.1);
    shots.save("console-buttons", &mut buttons)?;
    let mut codes = TrainCodePanel::new(74, 20);
    shots.save("console-train-code", &mut codes)?;
    let mut panel = AnnouncementPanel::default();
    input.progress = Some(Progress {
        block: 0,
        trip: 1,
        next_stop: Some(6),
        distance: 300.0,
        deviation: None,
        off_route: false,
        maneuver: None,
    });
    panel.update(&input, 0.1);
    shots.save("console-announcements", &mut panel)?;

    let mut d = ConsoleDisplay::booted();
    let mut moving = rail.clone();
    moving.effort = 0.0;
    moving.indications.clear();
    input.speed = 1.4;
    input.rail = Some(moving.clone());
    d.update(&input, 0.1);
    shots.save("console-1-moving", &mut d)?;
    moving.effort = 0.7;
    input.speed = 23.0;
    input.rail = Some(moving);
    d.key(Key::Digit(5));
    d.update(&input, 0.1);
    shots.save("console-2-night", &mut d)?;
    d.key(Key::Digit(5));
    input.speed = 0.0;
    let mut stopped = rail.clone();
    stopped.cars[0].doors_right = true;
    stopped.cars[1].fault = true;
    input.faults = vec!["Car 327B: Door 3 slow to close".to_owned()];
    input.rail = Some(stopped);
    d.update(&input, 0.1);
    shots.save("console-3-doors", &mut d)?;
    for (name, key) in [("4-faults", 1), ("5-volume", 2), ("6-train", 0)] {
        d.key(Key::Digit(key));
        d.update(&input, 0.1);
        shots.save(&format!("console-{name}"), &mut d)?;
    }
    input.faults.clear();

    let mph = 0.447_04;
    let mut rail = RailInput {
        line: "A".to_owned(),
        train: "104".to_owned(),
        cars: ["4001", "4002", "4027", "4028"].map(car).to_vec(),
        speed_limit: 79.0 * mph,
        target: Some((2_900.0, 45.0 * mph, Target::SpeedRestriction)),
        crossing: Some(24.0),
        milepost: Some(12.3),
        ..RailInput::default()
    };
    input.speed = 77.0 * mph;
    input.rail = Some(rail.clone());
    rail.effort = 0.5;
    let mut d = TrainDisplay::default();
    d.update(&input, 0.1);
    shots.save("commuter-0-vehicle", &mut d)?;
    d.key(Key::Digit(2));
    d.update(&input, 0.1);
    shots.save("commuter-1-faults", &mut d)?;
    let mut c = ControlDisplay::default();
    let mut a = CabSignal::default();
    c.update(&input, 0.1);
    a.update(&input, 0.1);
    shots.save("commuter-0-clear", &mut c)?;
    shots.save("commuter-0-signal", &mut a)?;
    rail.cab_signal = Aspect::Approach;
    rail.crossing = None;
    rail.target = Some((700.0, 0.0, Target::Signal));
    rail.warning = Some(5.4);
    input.rail = Some(rail.clone());
    c.update(&input, 0.1);
    a.update(&input, 0.1);
    shots.save("commuter-1-warning", &mut c)?;
    shots.save("commuter-1-signal", &mut a)?;
    rail.warning = None;
    rail.penalty = true;
    rail.cab_signal = Aspect::Stop;
    input.rail = Some(rail.clone());
    c.update(&input, 0.1);
    a.update(&input, 0.1);
    shots.save("commuter-2-penalty", &mut c)?;
    shots.save("commuter-2-signal", &mut a)?;
    rail.penalty = false;
    rail.control = TrainControl::Failed;
    rail.cab_signal = Aspect::Clear;
    input.rail = Some(rail);
    input.ambient_light = 0.0;
    c.update(&input, 0.1);
    a.update(&input, 0.1);
    shots.save("commuter-3-failed-night", &mut c)?;
    shots.save("commuter-3-signal-night", &mut a)
}

/// Route type, name, and headsign.
fn headsigns(gtfs: &Path) -> Result<BTreeSet<(String, String, String)>> {
    let read = |name: &str| csv::Reader::from_path(gtfs.join(name)).context(name.to_owned());
    let column = |r: &mut csv::Reader<std::fs::File>, name: &str| -> Result<usize> {
        r.headers()?
            .iter()
            .position(|h| h.trim_start_matches('\u{feff}') == name)
            .with_context(|| format!("no column {name}"))
    };
    let mut routes = std::collections::HashMap::new();
    let mut file = read("routes.txt")?;
    let id = column(&mut file, "route_id")?;
    let (short, kind) = (
        column(&mut file, "route_short_name")?,
        column(&mut file, "route_type")?,
    );
    for r in file.records() {
        let r = r?;
        routes.insert(r[id].to_owned(), (r[kind].to_owned(), r[short].to_owned()));
    }
    let mut out = BTreeSet::new();
    let mut file = read("trips.txt")?;
    let (id, headsign) = (
        column(&mut file, "route_id")?,
        column(&mut file, "trip_headsign")?,
    );
    for r in file.records() {
        let r = r?;
        if let Some((kind, name)) = routes.get(&r[id]) {
            out.insert((kind.clone(), name.clone(), r[headsign].trim().to_owned()));
        }
    }
    Ok(out)
}

/// Pages of signs in columns, at 3 pixels per LED.
fn sheet(shots: &Shots, name: &str, signs: &[Image], columns: usize, rows: usize) -> Result<()> {
    let Some(first) = signs.first() else {
        return Ok(());
    };
    let (w, h) = (first.width() / 2 + 8, first.height() / 2 + 8);
    for (i, chunk) in signs.chunks(columns * rows).enumerate() {
        let used = chunk.len().div_ceil(columns) as u32;
        let mut sheet = Pixmap::new(w * columns as u32, h * used).context("sheet size")?;
        sheet.fill(tiny_skia::Color::from_rgba8(90, 90, 90, 255));
        let paint = PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        for (n, sign) in chunk.iter().enumerate() {
            let at = Transform::from_scale(0.5, 0.5).post_translate(
                ((n % columns) as u32 * w + 4) as f32,
                ((n / columns) as u32 * h + 4) as f32,
            );
            sheet.draw_pixmap(0, 0, sign.as_ref(), &paint, at, None);
        }
        shots.write(&format!("{name}-{i:02}"), &sheet)?;
    }
    Ok(())
}

fn signs(shots: &Shots, gtfs: &Path) -> Result<()> {
    let input = scenario();
    let all = headsigns(gtfs)?;
    let mut index = String::new();
    let mut sheets = vec![
        (
            SignKind::Front,
            "signs-front",
            3,
            Vec::new(),
            HashSet::new(),
        ),
        (SignKind::Side, "signs-side", 4, Vec::new(), HashSet::new()),
        (SignKind::Rear, "signs-rear", 8, Vec::new(), HashSet::new()),
        (
            SignKind::TrainFront,
            "signs-train-front",
            3,
            Vec::new(),
            HashSet::new(),
        ),
        (
            SignKind::TrainSide,
            "signs-train-side",
            4,
            Vec::new(),
            HashSet::new(),
        ),
        (
            SignKind::CommuterFront,
            "signs-commuter-front",
            4,
            Vec::new(),
            HashSet::new(),
        ),
        (
            SignKind::CommuterSide,
            "signs-commuter-side",
            3,
            Vec::new(),
            HashSet::new(),
        ),
    ];
    for (kind, route, headsign) in &all {
        index.push_str(&format!("{route} | {headsign}\n"));
        let content = SignInput {
            trip: Some((route.clone(), headsign.clone())),
            ..SignInput::default()
        };
        for (sign_kind, _, _, images, seen) in &mut sheets {
            let vehicle = match sign_kind {
                SignKind::TrainFront | SignKind::TrainSide => "0",
                SignKind::CommuterFront | SignKind::CommuterSide => "2",
                _ => "3",
            };
            if vehicle != kind {
                continue;
            }
            let mut s = sign(*sign_kind, &content, &input);
            let mut shown = Vec::new();
            // A sign has a handful of pages, and then repeats.
            for _ in 0..8 {
                let dots = s.dots();
                if shown.contains(&dots) {
                    break;
                }
                if seen.insert(dots.lit.clone()) {
                    let mut image = s.image();
                    s.draw(&mut image);
                    images.push(image);
                }
                shown.push(dots);
                s.update(
                    &DeviceInput {
                        sign: content.clone(),
                        ..input.clone()
                    },
                    3.0,
                );
            }
        }
    }
    std::fs::write(shots.dir.join("signs-index.txt"), index)?;
    for (_, name, columns, images, _) in &sheets {
        sheet(shots, name, images, *columns, 26)?;
    }
    Ok(())
}

fn other_signs(shots: &Shots) -> Result<()> {
    let mut input = scenario();
    input.progress = Some(Progress {
        block: 0,
        trip: 1,
        next_stop: Some(2),
        distance: 10.0,
        deviation: None,
        off_route: false,
        maneuver: None,
    });
    let trip = |route: &str, headsign: &str| SignInput {
        trip: Some((route.to_owned(), headsign.to_owned())),
        run: Some("17".to_owned()),
        ..SignInput::default()
    };
    let content = trip("6", "Auraria via 6th");
    for (name, kind) in [
        ("sign-front", SignKind::Front),
        ("sign-side", SignKind::Side),
        ("sign-rear", SignKind::Rear),
        ("sign-dash", SignKind::Dash),
        ("sign-interior", SignKind::Interior),
    ] {
        shots.save(name, &mut sign(kind, &content, &input))?;
    }
    input.stop_requested = true;
    let mut s = Sign::new(SignKind::Interior);
    s.update(&input, 0.0);
    s.update(&input, 3.5);
    shots.save("sign-interior-stop-requested", &mut s)?;
    let train = trip("L", "Train to 30th & Downing");
    shots.save(
        "sign-train-interior",
        &mut sign(SignKind::TrainInterior, &train, &input),
    )
}

fn tickets(shots: &Shots) -> Result<()> {
    for (name, kind) in [
        ("ticket-three-hour", TicketKind::ThreeHour),
        ("ticket-day", TicketKind::Day),
    ] {
        let mut ticket = PaperTicket::default();
        ticket.update(
            &DeviceInput {
                ambient_light: 1.0,
                ticket: Some(TicketFace {
                    kind,
                    route: "15".to_owned(),
                    operator: "12345".to_owned(),
                }),
                ..scenario()
            },
            0.0,
        );
        shots.save(name, &mut ticket)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let dir = args.next().context("usage: screens OUT_DIR [GTFS_DIR]")?;
    std::fs::create_dir_all(&dir)?;
    let shots = Shots { dir };
    if let Some(gtfs) = args.next() {
        return signs(&shots, &gtfs);
    }
    terminal(&shots)?;
    validator(&shots)?;
    farebox(&shots)?;
    controller(&shots)?;
    dash(&shots)?;
    train(&shots)?;
    tickets(&shots)?;
    other_signs(&shots)
}
