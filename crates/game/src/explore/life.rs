//! The traffic below the drone, which another thread moves between two frames.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded};
use glam::DVec3;
use rtd_core::ridership::Ridership;
use rtd_schedule::Day;
use rtd_traffic::{Config, DT, Player, Traffic, Walker};
use rtd_world::World;

use super::patrons::Patrons;
use crate::sim::street;
use crate::weather;

/// Seconds to simulate before the player arrives, in which cars and people
/// spread out.
const WARM_UP: f64 = 12.0;
/// Time for steps in a frame when the clock runs faster, while the frame waits.
const HASTE: Duration = Duration::from_millis(2);

/// See [`Config::buses`].  The height of the drone does not count, or buses and
/// trains would vanish in sight as the drone sinks.
const BUSES: f64 = 1800.0;
const TRAINS: f64 = 5000.0;

/// What traffic needs to know about a moment.
#[derive(Clone)]
pub struct Scene {
    pub day: Arc<Day>,
    pub ridership: Option<Arc<Ridership>>,
    pub world: Arc<World>,
    pub weather: weather::Day,
    /// Traffic lives around this point.
    pub focus: DVec3,
    /// See [`Config::span`].
    pub span: f64,
    /// Whether the camera can tell people apart at the stops.
    pub close: bool,
}

/// Whoever moves below.
pub struct Town {
    traffic: Traffic,
    patrons: Patrons,
}

struct Errand {
    scene: Scene,
    /// Made anew when missing.
    town: Option<Box<Town>>,
    /// Seconds of the service day at the last step.
    time: f64,
    steps: u32,
    /// Leaves steps out once the time is over.
    limit: Option<Duration>,
}

impl Errand {
    fn run(&mut self, stop: &AtomicBool) {
        let Scene {
            day,
            ridership,
            world,
            weather,
            focus,
            span,
            close,
        } = &self.scene;
        let town = self.town.get_or_insert_with(|| {
            let config = Config {
                incidents: 0.0,
                walkers: 400,
                buses: BUSES,
                trains: TRAINS,
                ..Config::default()
            };
            Box::new(Town {
                traffic: Traffic::new(world, day.clone(), config),
                patrons: Patrons::default(),
            })
        });
        let Town { traffic, patrons } = &mut **town;
        traffic.resize(*span, (600.0 * span - 300.0) as usize);
        let watcher = Player::observer(*focus);
        let began = Instant::now();
        for i in 0..self.steps {
            let late = self.limit.is_some_and(|l| i > 0 && began.elapsed() > l);
            if late || stop.load(Ordering::Relaxed) {
                return;
            }
            self.time += DT;
            let sky = street::sky(weather, self.time);
            traffic.step(world, self.time, &sky, &watcher);
            if *close {
                let counts = ridership.as_deref();
                patrons.step(world, day, counts, traffic, *focus, self.time);
            } else {
                patrons.clear(traffic);
            }
        }
    }
}

pub struct Life {
    orders: Sender<Errand>,
    back: Receiver<Errand>,
    stop: Arc<AtomicBool>,
    /// `None` while the other thread has the traffic.
    here: Option<Box<Town>>,
    away: bool,
    /// Seconds of the service day at the last step.
    time: f64,
    /// Seconds since then.
    owed: f64,
}

impl Life {
    /// Prepares traffic for `start` on another thread.  `old` is traffic of the
    /// same day, which saves time.
    pub fn new(scene: Scene, start: f64, old: Option<Box<Town>>) -> Self {
        let (orders, jobs) = bounded::<Errand>(1);
        let (done, back) = bounded(1);
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        std::thread::spawn(move || {
            for mut e in jobs {
                e.run(&halt);
                if done.send(e).is_err() {
                    return;
                }
            }
        });
        let time = start - WARM_UP;
        let steps = (WARM_UP / DT).round() as u32;
        let away = orders
            .send(Errand {
                scene,
                town: old,
                time,
                steps,
                limit: None,
            })
            .is_ok();
        Self {
            orders,
            back,
            stop,
            here: None,
            away,
            time,
            owed: WARM_UP,
        }
    }

    /// The clock loses what steps were left out.
    fn take(&mut self, e: Errand) {
        self.away = false;
        self.time = e.time;
        self.owed -= f64::from(e.steps) * DT;
        self.here = e.town;
    }

    /// Waits for the other thread.
    fn collect(&mut self) {
        if self.away {
            match self.back.recv() {
                Ok(e) => self.take(e),
                Err(_) => {
                    tracing::error!("the traffic stopped");
                    self.away = false;
                }
            }
        }
    }

    /// Turns lights on and off for the weather at `time`, until the next step.
    pub fn relight(&mut self, weather: &weather::Day, time: f64) {
        self.collect();
        if let Some(t) = &mut self.here {
            t.traffic.relight(&street::sky(weather, time));
        }
    }

    /// Whether traffic is there.  Never waits.
    pub fn ready(&mut self) -> bool {
        if self.away
            && let Ok(e) = self.back.try_recv()
        {
            self.take(e);
        }
        !self.away
    }

    pub fn traffic(&self) -> Option<&Traffic> {
        self.here.as_deref().map(|t| &t.traffic)
    }

    /// Riders at the stops below.
    pub fn patrons(&self) -> &[Walker] {
        self.here.as_deref().map_or(&[], |t| t.patrons.walkers())
    }

    /// Seconds of the service day.
    pub fn now(&self) -> f64 {
        self.time + self.owed
    }

    /// Fraction of the way from the last step to the next.
    pub fn tick(&self) -> f64 {
        self.owed / DT
    }

    /// Lets `dt` seconds pass, `pace` times as fast, or as fast as the traffic
    /// can follow.
    pub fn advance(&mut self, scene: &Scene, dt: f64, pace: f64) {
        self.collect();
        self.owed += dt * pace;
        let limit = (pace > 1.0).then_some(HASTE);
        if let Some(mut e) = self.errand(scene, self.owed, limit) {
            e.run(&self.stop);
            self.take(e);
        }
    }

    /// Starts on what the next frame needs, if that comes in `dt` seconds.
    /// Until [`Life::advance`], the traffic is away.
    pub fn hurry(&mut self, scene: &Scene, dt: f64, pace: f64) {
        let limit = (pace > 1.0).then(|| Duration::from_secs_f64(dt * 0.8));
        if let Some(e) = self.errand(scene, self.owed + dt * pace, limit) {
            self.away = self.orders.send(e).is_ok();
        }
    }

    /// The steps in `owed` seconds, if any.
    fn errand(&mut self, scene: &Scene, owed: f64, limit: Option<Duration>) -> Option<Errand> {
        let steps = (owed / DT).floor() as u32;
        let town = Some(self.here.take_if(|_| steps > 0)?);
        Some(Errand {
            scene: scene.clone(),
            town,
            time: self.time,
            steps,
            limit,
        })
    }

    /// Gives the traffic away, unless the other thread is still at work.
    pub fn release(&mut self) -> Option<Box<Town>> {
        self.ready();
        self.here.take()
    }
}

impl Drop for Life {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Freeing the traffic takes longer than a frame.
        if let Some(t) = self.here.take() {
            std::thread::spawn(move || drop(t));
        }
    }
}
