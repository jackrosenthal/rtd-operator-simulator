//! Simulates a place, and draws the result from above.
//!
//! ```sh
//! cargo run --release -p rtd-traffic --example map -- \
//!     --at 39.7402,-104.9872 --time 17:15 --out colfax.png
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec2, DVec3};
use rtd_core::geo;
use rtd_core::pack::DataArgs;
use rtd_core::world::RoadClass;
use rtd_schedule::Schedule;
use rtd_traffic::{
    Activity, Aspect, Config, DT, Event, Gait, Kind, Player, PropKind, RailAspect, Rect, Traffic,
    Turning, WalkSign, Weather,
};
use rtd_world::{Focus, StreamConfig, World};
use tiny_skia::{Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Parser)]
struct Args {
    /// Latitude and longitude of the center.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value = "17:15")]
    time: String,
    #[arg(long, default_value = "2026-10-14")]
    date: jiff::civil::Date,
    /// Seconds to simulate before drawing.
    #[arg(long, default_value_t = 120.0)]
    run: f64,
    /// Meters from side to side.
    #[arg(long, default_value_t = 240.0)]
    width: f64,
    #[arg(long, default_value_t = 1)]
    frames: usize,
    /// Seconds between frames.
    #[arg(long, default_value_t = 10.0)]
    every: f64,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[arg(long, default_value_t = 0.0)]
    snow: f64,
    #[arg(long, default_value_t = 0.0)]
    ice: f64,
    /// Multiplies how often crashes, road work, and sirens occur.
    #[arg(long, default_value_t = 1.0)]
    incidents: f64,
    /// Lists vehicles that have stood for a while, and why.
    #[arg(long)]
    explain: bool,
    /// Sends a fire engine past the center at once.
    #[arg(long)]
    siren: bool,
    /// Where to draw, in meters east and north of the center.  One number
    /// follows sirens instead.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    look: Vec<f64>,
    #[arg(long, default_value = "map.png")]
    out: PathBuf,
    #[command(flatten)]
    data: DataArgs,
}

const W: u32 = 960;
const H: u32 = 720;

struct Canvas {
    map: Pixmap,
    center: DVec2,
    scale: f64,
}

impl Canvas {
    fn at(&self, p: DVec2) -> (f32, f32) {
        let d = (p - self.center) * self.scale;
        ((W as f64 / 2.0 + d.x) as f32, (H as f64 / 2.0 - d.y) as f32)
    }

    fn poly(&mut self, points: &[DVec2], color: [u8; 3], alpha: f64) {
        let mut b = PathBuilder::new();
        for (i, p) in points.iter().enumerate() {
            let (x, y) = self.at(*p);
            if i == 0 {
                b.move_to(x, y);
            } else {
                b.line_to(x, y);
            }
        }
        b.close();
        let Some(path) = b.finish() else { return };
        self.map.fill_path(
            &path,
            &paint(color, alpha),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    fn line(&mut self, points: &[DVec2], width: f64, color: [u8; 3]) {
        let mut b = PathBuilder::new();
        for (i, p) in points.iter().enumerate() {
            let (x, y) = self.at(*p);
            if i == 0 {
                b.move_to(x, y);
            } else {
                b.line_to(x, y);
            }
        }
        let Some(path) = b.finish() else { return };
        let stroke = Stroke {
            width: ((width * self.scale) as f32).max(0.7),
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        self.map.stroke_path(
            &path,
            &paint(color, 1.0),
            &stroke,
            Transform::identity(),
            None,
        );
    }

    fn dot(&mut self, p: DVec2, radius: f64, color: [u8; 3]) {
        let (x, y) = self.at(p);
        let Some(path) = PathBuilder::from_circle(x, y, (radius * self.scale) as f32) else {
            return;
        };
        self.map.fill_path(
            &path,
            &paint(color, 1.0),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    fn rect(&mut self, r: &Rect, color: [u8; 3], alpha: f64) {
        self.poly(&r.corners(), color, alpha);
    }
}

fn paint(c: [u8; 3], alpha: f64) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], (alpha.clamp(0.0, 1.0) * 255.0) as u8);
    p.anti_alias = true;
    p
}

const RED: [u8; 3] = [235, 50, 40];
const AMBER: [u8; 3] = [250, 190, 30];
const GREEN: [u8; 3] = [50, 210, 90];

fn signal_color(a: Aspect) -> [u8; 3] {
    match a {
        Aspect::Red | Aspect::FlashingRed => RED,
        Aspect::Yellow | Aspect::YellowArrow => AMBER,
        Aspect::FlashingYellowArrow | Aspect::FlashingYellow => [255, 130, 0],
        Aspect::Green => GREEN,
        Aspect::GreenArrow => [40, 230, 220],
    }
}

fn vehicle_color(kind: Kind) -> [u8; 3] {
    match kind {
        Kind::Bus => [225, 60, 60],
        Kind::Train => [200, 60, 160],
        Kind::OtherBus => [240, 140, 50],
        Kind::SchoolBus => [250, 200, 0],
        Kind::PoliceCar | Kind::FireEngine | Kind::Ambulance => [40, 90, 255],
        Kind::Snowplow | Kind::DumpTruck | Kind::GarbageTruck => [255, 150, 60],
        Kind::Semi | Kind::DeliveryTruck => [120, 160, 230],
        Kind::Bicycle | Kind::Scooter | Kind::Motorcycle => [160, 240, 160],
        Kind::Pickup | Kind::CargoVan => [170, 190, 215],
        _ => [205, 215, 225],
    }
}

fn draw(world: &World, traffic: &Traffic, center: DVec2, width: f64) -> Pixmap {
    let mut c = Canvas {
        map: Pixmap::new(W, H).expect("the size is positive"),
        center,
        scale: W as f64 / width,
    };
    c.map.fill(Color::from_rgba8(38, 44, 40, 255));
    let near = |p: &[f32; 3]| DVec2::new(p[0] as f64, p[1] as f64).distance(center) < width * 1.2;
    let flat = |v: &[[f32; 3]]| -> Vec<DVec2> {
        v.iter()
            .map(|p| DVec2::new(p[0] as f64, p[1] as f64))
            .collect()
    };
    for walk in [true, false] {
        for e in &world.roads.edges {
            let foot = matches!(
                e.class,
                RoadClass::Footway | RoadClass::Cycleway | RoadClass::Pedestrian
            );
            if foot != walk || !e.points.iter().any(near) {
                continue;
            }
            let shade = if foot {
                [66, 70, 66]
            } else if e.bridge {
                [96, 98, 104]
            } else {
                [78, 80, 86]
            };
            c.line(&flat(&e.points), e.width() as f64, shade);
        }
    }
    for e in &world.rails.edges {
        if e.points.iter().any(near) {
            c.line(&flat(&e.points), 1.4, [130, 105, 80]);
        }
    }
    for l in traffic.lanes_near(center, width * 0.8) {
        c.line(&l, 0.12, [140, 140, 120]);
    }
    for x in traffic.crossings() {
        let color = if x.active { RED } else { [90, 60, 60] };
        c.dot(x.position.truncate(), 2.0 + x.gates * 2.0, color);
    }
    for h in traffic.heads_near(center, width) {
        let Some(s) = traffic.signal(h.id) else {
            continue;
        };
        let side = DVec2::from_angle(h.heading).perp();
        for (k, a) in [(-1.0, s.left), (0.0, s.through), (1.0, s.right)] {
            if let Some(a) = a {
                c.dot(h.position - side * k * 2.2, 0.9, signal_color(a));
            }
        }
    }
    for s in traffic.rail_signals() {
        let p = s.position.truncate() - DVec2::from_angle(s.heading).perp() * 2.5;
        let color = match s.aspect {
            RailAspect::Stop => RED,
            RailAspect::Approach => AMBER,
            RailAspect::Clear => GREEN,
        };
        c.dot(p, 1.6, color);
    }
    for v in traffic.vehicles() {
        for s in &v.sections {
            c.rect(&s.rect(), vehicle_color(v.kind), 0.25 + 0.75 * v.presence);
        }
        let (first, last) = (
            v.sections[0].rect(),
            v.sections[v.sections.len() - 1].rect(),
        );
        let nose = first.center + first.axis * (first.half.x - 0.7);
        let glass = Rect {
            center: nose,
            axis: first.axis,
            half: DVec2::new(0.45, first.half.y * 0.8),
        };
        c.rect(&glass, [25, 30, 40], 1.0);
        let tail = last.center - last.axis * last.half.x;
        for side in [-1.0, 1.0] {
            let edge = last.axis.perp() * last.half.y * 0.75 * side;
            if v.lights.brake {
                c.dot(tail + edge, 0.35, RED);
            }
            let turning = match v.lights.turning {
                Turning::Left => side > 0.0,
                Turning::Right => side < 0.0,
                Turning::Straight => v.lights.hazard,
            };
            if turning {
                c.dot(tail + edge * 1.3, 0.45, AMBER);
                c.dot(nose + edge * 1.3, 0.45, AMBER);
            }
        }
        if v.lights.beacon {
            let sides = [([255, 40, 40], 0.5), ([60, 90, 255], -0.5)];
            for (color, side) in sides {
                c.dot(first.center + first.axis.perp() * side, 0.55, color);
            }
        }
        if v.doors > 0.0 {
            let curb = nose - first.axis.perp() * first.half.y;
            c.dot(curb, 0.5, GREEN);
        }
        if matches!(v.activity, Activity::Parked) {
            c.dot(first.center, 0.4, [90, 90, 90]);
        }
    }
    for w in traffic.walkers() {
        let color = match w.gait {
            Gait::Walking => [240, 220, 170],
            Gait::Waiting => AMBER,
            Gait::Crossing {
                sign: Some(WalkSign::DontWalk),
            } => [255, 60, 220],
            Gait::Crossing { .. } => GREEN,
        };
        c.dot(w.position.truncate(), 0.45, color);
    }
    for p in traffic.props() {
        let color = match p.kind {
            PropKind::Cone | PropKind::Barrel => [255, 120, 20],
            PropKind::Flare | PropKind::Reflector => [255, 40, 90],
            _ => [255, 220, 0],
        };
        c.dot(p.position.truncate(), 0.5, color);
    }
    c.dot(center, 0.8, [255, 255, 255]);
    c.map
}

fn main() -> Result<()> {
    let args = Args::parse();
    let data = args.data.dir.clone();
    let [lat, lon] = args.at[..] else {
        anyhow::bail!("--at takes a latitude and a longitude");
    };
    let mut world = World::load(&data, StreamConfig::default())?;
    let schedule = Schedule::load(&data)?;
    let day = std::sync::Arc::new(schedule.day(args.date));
    let center: DVec2 = geo::project(lat, lon);
    world.finish(&[Focus {
        pos: center,
        radius: 300.0,
    }]);
    let height = world
        .ground_within(center, 1600.0, 3000.0)
        .map_or(1600.0, |h| h.z);
    let (h, m) = args
        .time
        .split_once(':')
        .context("--time takes hours and minutes")?;
    let start = h.parse::<f64>()? * 3600.0 + m.parse::<f64>()? * 60.0;
    let config = Config {
        seed: args.seed,
        incidents: args.incidents,
        ..Config::default()
    };
    let clock = Instant::now();
    let mut traffic = Traffic::new(&world, day, config);
    println!("set up in {:.0?}", clock.elapsed());
    let weather = Weather {
        snow: args.snow,
        snow_cover: args.snow,
        ice: args.ice,
        ..Weather::default()
    };
    let player = Player::observer(DVec3::new(center.x, center.y, height));
    let mut spent: Vec<Duration> = Vec::new();
    let mut tick = 0u64;
    let mut horns = 0;
    for frame in 0..args.frames {
        let until = args.run + args.every * frame as f64;
        while tick == 0 || (tick as f64) * DT < until {
            let clock = Instant::now();
            traffic.step(&world, start + tick as f64 * DT, &weather, &player);
            spent.push(clock.elapsed());
            for e in traffic.events() {
                match e {
                    Event::Horn { .. } => horns += 1,
                    Event::Collision { vehicle, speed, .. } => {
                        let at = traffic
                            .vehicle(*vehicle)
                            .map(|v| v.front().truncate() - center);
                        println!(
                            "{:.0} s: collision at {speed:.1} m/s, {at:.0?}",
                            tick as f64 * DT
                        );
                    }
                    _ => {}
                }
            }
            tick += 1;
            if args.siren && tick == 300 && !traffic.send_siren(&world, Kind::FireEngine) {
                println!("no siren found a way");
            }
        }
        let out = if args.frames == 1 {
            args.out.clone()
        } else {
            let stem = args.out.with_extension("");
            PathBuf::from(format!("{}-{frame}.png", stem.display()))
        };
        let siren = traffic
            .vehicles()
            .iter()
            .find(|v| v.activity == Activity::Responding);
        if let Some(v) = siren {
            println!("siren at {:.1} m/s: {:?}", v.speed, traffic.explain(v.id));
            for o in traffic.vehicles() {
                let r = o.front() - v.front();
                if r.length() < 30.0 && o.id != v.id {
                    let text = traffic.explain(o.id).unwrap_or_default();
                    println!("    {:?} at {:.0?} {:.1} m/s: {text}", o.kind, r, o.speed);
                }
            }
        }
        let at = match args.look[..] {
            [x, y] => center + DVec2::new(x, y),
            [_] => siren.map_or(center, |v| v.front().truncate()),
            _ => center,
        };
        draw(&world, &traffic, at, args.width).save_png(&out)?;
        println!("{}: {:?}, {horns} horns", out.display(), traffic.work());
        for s in traffic.scenes() {
            println!("  {:?} at {:.0}", s.kind, s.start.truncate() - center);
        }
        if args.explain {
            let center = match args.look[..] {
                [x, y] => center + DVec2::new(x, y),
                _ => center,
            };
            println!("{}", traffic.census());
            let of = |f: fn(&Gait) -> bool| traffic.walkers().iter().filter(|w| f(&w.gait)).count();
            println!(
                "{} people walk, {} wait, {} cross",
                of(|g| *g == Gait::Walking),
                of(|g| *g == Gait::Waiting),
                of(|g| matches!(g, Gait::Crossing { .. }))
            );
            for c in traffic.crossings() {
                if c.position.truncate().distance(center) < 150.0 {
                    println!(
                        "  crossing {} active {} gates {:.1} occupied {} since {:.0}",
                        c.id, c.active, c.gates, c.occupied, c.since
                    );
                }
            }
            for h in traffic.heads_near(center, 60.0) {
                println!("  head {:?} {:?}", h.id, traffic.signal(h.id));
            }
            for v in traffic.vehicles() {
                let gap = v.front().truncate().distance(center);
                let bus = v.kind == Kind::Bus;
                if (bus || v.speed < 0.1) && gap < args.width / 2.0 {
                    let d = (v.front().truncate() - center) * W as f64 / args.width;
                    println!(
                        "  {} {:?} at {:.0},{:.0} px, {:.1} m/s, {:?}: {}",
                        v.id.0,
                        v.kind,
                        W as f64 / 2.0 + d.x,
                        H as f64 / 2.0 - d.y,
                        v.speed,
                        v.activity,
                        traffic.explain(v.id).unwrap_or_default()
                    );
                }
            }
        }
    }
    println!("first step {:.0?}", spent.remove(0));
    spent.sort_unstable();
    if !spent.is_empty() {
        let at = |q: f64| spent[((spent.len() - 1) as f64 * q) as usize];
        println!(
            "steps: median {:.2?}, 99% {:.2?}, most {:.2?}",
            at(0.5),
            at(0.99),
            at(1.0)
        );
    }
    Ok(())
}
