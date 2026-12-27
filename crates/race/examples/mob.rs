//! Races several processes against each other over the loopback address, and
//! reports how well the players' machines guessed.
//!
//!     cargo run --release -p rtd-race --example mob -- --players 8 --delay 20 \
//!         --jitter 10 --loss 1

use std::net::{Ipv4Addr, SocketAddr};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use rtd_race::body::Roster;
use rtd_race::bus::Controls;
use rtd_race::client::{Client, join};
use rtd_race::driver::drive;
use rtd_race::host::{Plan, host};
use rtd_race::net::Rough;
use rtd_race::wire::{Hello, Ride, Settings};

#[derive(Parser)]
struct Args {
    /// Processes, the host's included.
    #[arg(long, default_value_t = 2)]
    players: usize,
    #[arg(long, default_value_t = 1)]
    laps: u8,
    /// Milliseconds each way.
    #[arg(long, default_value_t = 0.0)]
    delay: f32,
    #[arg(long, default_value_t = 0.0)]
    jitter: f32,
    /// Percent.
    #[arg(long, default_value_t = 0.0)]
    loss: f32,
    /// Seconds until the race ends anyhow.
    #[arg(long, default_value_t = 200)]
    limit: u64,
    #[arg(long, hide = true)]
    join: Option<SocketAddr>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let rough = Rough {
        delay: args.delay,
        jitter: args.jitter,
        loss: args.loss,
    };
    let roster = Roster::load()?;
    let me = Hello {
        version: "mob".into(),
        map: 0,
        name: format!("Process {}", std::process::id()),
        ride: Ride {
            bus: (std::process::id() % roster.models().len() as u32) as u8,
            livery: String::new(),
        },
    };
    if let Some(at) = args.join {
        let line = join(at, &me, rough, roster.clone())?;
        return race(Client::new(line, roster), &args, 0);
    }
    let settings = Settings {
        laps: args.laps,
        ..Settings::default()
    };
    let plan = Plan {
        name: "Mob".into(),
        me,
        settings,
        open: Some(0),
        seats: args.players,
        rough,
        roster: roster.clone(),
    };
    let (line, port) = host(plan)?;
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port.context("no port")?));
    let mut others = Vec::new();
    for _ in 1..args.players {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(["--join", &at.to_string()]);
        for (flag, value) in [
            ("--delay", args.delay),
            ("--jitter", args.jitter),
            ("--loss", args.loss),
        ] {
            command.args([flag, &value.to_string()]);
        }
        command.args(["--limit", &args.limit.to_string()]);
        others.push(command.spawn()?);
    }
    race(Client::new(line, roster), &args, args.players)?;
    for mut other in others {
        if !other.wait()?.success() {
            bail!("a player failed");
        }
    }
    Ok(())
}

/// Drives until the race ends.  The host waits for `players`.
fn race(mut c: Client, args: &Args, players: usize) -> Result<()> {
    let start = Instant::now();
    let mut last = Instant::now();
    let (mut started, mut loaded, mut behind) = (false, false, 0.0_f32);
    loop {
        sleep(Duration::from_millis(8));
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        behind = behind.max(dt);
        let controls = match &c.run {
            Some(r) => {
                r.me.map_or(Controls::default(), |i| drive(&r.now, &r.track, i))
            }
            None => Controls::default(),
        };
        c.update(dt, controls);
        let here = c.lobby.iter().flat_map(|l| l.players.iter().flatten());
        if players > 0 && !started && here.count() == players {
            c.start();
            started = true;
        }
        if c.run.is_some() && !loaded {
            c.loaded();
            loaded = true;
        }
        let ended = c.run.as_ref().and_then(|r| r.now.ended.map(|s| (s, r)));
        let done = ended.is_some_and(|(s, r)| r.now.step > s + 60);
        if done || c.end.is_some() || start.elapsed() > Duration::from_secs(args.limit) {
            break;
        }
    }
    let run = c.run.as_ref().context("the race never began")?;
    let me = run.me.context("no place on the grid")?;
    let order = run.now.order(&run.track);
    let [own, rest] = run.drift.map(|d| {
        let mean = d.sum / d.count.max(1) as f32;
        let share = 100.0 * d.large as f32 / d.count.max(1) as f32;
        format!(
            "mean {mean:.3} m, most {:.2} m, {share:.2} % over 0.5 m",
            d.most
        )
    });
    println!(
        "place {me}: order {order:?}, finish {:?} s, slowest frame {:.0} ms, end {:?}\n  \
         own bus corrected by {own}\n  other buses by {rest}",
        run.now.finish(&run.track, me),
        behind * 1000.0,
        c.end,
    );
    if run.now.ended.is_none() {
        bail!("place {me} did not see the end of the race");
    }
    if players > 0 {
        // Lets the others see the end too.
        for _ in 0..200 {
            c.update(0.01, Controls::default());
            sleep(Duration::from_millis(10));
        }
    }
    Ok(())
}
